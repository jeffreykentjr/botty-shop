//! Resolve revisioned nested positions before asking the geometry worker to compose.
use super::*;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Frame {
    pub translation_m: [f64; 3],
    pub rotation_xyzw: [f64; 4],
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Use {
    kind: Kind,
    part: String,
    frame: Option<Frame>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Assembly {
    pub(super) kind: Kind,
    children: Map<Use>,
}

#[derive(Debug, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Rule {
    pub(super) when: Map<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) requires: Map<String>,
    /// Choices this condition rules out, such as a tire that does not fit a body.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(super) excludes: Map<String>,
}

/// `--set-all` choices: a revision for every position of a kind, except positions a `--set` pins.
#[derive(Default)]
pub(super) struct Fill {
    pub by_kind: Map<String>,
    pub pinned: BTreeSet<String>,
}

pub(super) struct Resolution {
    /// Kinds whose `--set-all` revision filled at least one position.
    pub filled: BTreeSet<String>,
    pub leaves: Map<Value>,
    pub assemblies: Map<String>,
    pub used_rules: Map<Value>,
}

impl Session {
    /// Freeze a named revision's definition, or report a different earlier one.
    pub(super) fn bind_definition(
        &self,
        group: &str,
        name: &str,
        value: &impl Serialize,
        keep: bool,
        found: &mut Vec<PreflightError>,
    ) -> Result<()> {
        let bytes = encoded(value)?;
        if let Some(existing) = self.db.get(group, name)?
            && bytes != existing
        {
            found.push(PreflightError::RevisionRebind {
                group: group.into(),
                name: name.into(),
            });
            return Ok(());
        }
        if keep {
            self.db.insert(group, name, &bytes)?;
        }
        Ok(())
    }

    /// Walk the nested positions from the root mounts, collecting every violation.
    pub(super) fn resolve_assembly(
        &self,
        catalog: &Catalog,
        selected: &Map<String>,
        fill: &Fill,
        keep: bool,
        found: &mut Vec<PreflightError>,
    ) -> Result<Resolution> {
        let mut pending = Vec::new();
        let mut choices = Map::new();
        let mut result = Resolution {
            filled: BTreeSet::new(),
            leaves: Map::new(),
            assemblies: Map::new(),
            used_rules: Map::new(),
        };
        for (role, kind) in &catalog.slots {
            if role.contains("__") {
                found.push(PreflightError::ReservedSeparator { path: role.clone() });
                continue;
            }
            let Some(id) = selected.get(role).or(fill.by_kind.get(&kind.0)) else {
                found.push(PreflightError::MissingSelection { path: role.clone() });
                continue;
            };
            pending.push((
                role.clone(),
                kind.clone(),
                id.clone(),
                Vec::<Frame>::new(),
                Vec::<String>::new(),
            ));
        }
        while let Some((path, kind, default, frames, ancestors)) = pending.pop() {
            let id = match fill.by_kind.get(&kind.0) {
                Some(id) if !fill.pinned.contains(&path) => {
                    result.filled.insert(kind.0.clone());
                    id
                }
                _ => selected.get(&path).unwrap_or(&default),
            };
            choices.insert(path.clone(), id.clone());
            if let Some(assembly) = catalog.assemblies.get(id) {
                if catalog.parts.contains_key(id)
                    || assembly.kind != kind
                    || assembly.children.is_empty()
                {
                    found.push(PreflightError::InvalidAssembly {
                        path,
                        assembly: id.clone(),
                    });
                    continue;
                }
                if ancestors.contains(id) {
                    found.push(PreflightError::Cycle {
                        path,
                        assembly: id.clone(),
                    });
                    continue;
                }
                self.bind_definition("assembly-revisions", id, assembly, keep, found)?;
                result.assemblies.insert(path.clone(), id.clone());
                let mut next = ancestors;
                next.push(id.clone());
                for (name, child) in &assembly.children {
                    let child_path = format!("{path}__{name}");
                    if !slug_ok(name) {
                        found.push(PreflightError::InvalidIdentifier {
                            path: child_path,
                            value: name.clone(),
                        });
                        continue;
                    }
                    if name.contains("__") {
                        found.push(PreflightError::ReservedSeparator { path: child_path });
                        continue;
                    }
                    let mut nested = frames.clone();
                    if let Some(frame) = &child.frame {
                        let norm: f64 = frame.rotation_xyzw.iter().map(|x| x * x).sum();
                        let unit = (norm - 1.0).abs() < 1e-6;
                        if !unit {
                            found.push(PreflightError::InvalidRotation { path: child_path });
                            continue;
                        }
                        nested.push(frame.clone());
                    }
                    pending.push((
                        child_path,
                        child.kind.clone(),
                        child.part.clone(),
                        nested,
                        next.clone(),
                    ));
                }
            } else {
                let Some(part) = catalog.parts.get(id) else {
                    found.push(PreflightError::UnknownPart {
                        path,
                        part: id.clone(),
                    });
                    continue;
                };
                if part.kind != kind {
                    found.push(PreflightError::KindMismatch {
                        path,
                        part: id.clone(),
                        expected: kind.0.clone(),
                        found: part.kind.0.clone(),
                    });
                    continue;
                }
                let mut leaf = json!({"id":id,"part":part,"mount_m":null});
                if !frames.is_empty() {
                    leaf["frames"] = json!(frames);
                }
                result.leaves.insert(path, leaf);
            }
        }
        for path in selected.keys().filter(|k| !choices.contains_key(*k)) {
            found.push(PreflightError::UndeclaredOccurrence { path: path.clone() });
        }
        for (name, rule) in &catalog.rules {
            if rule.when.is_empty() || (rule.requires.is_empty() && rule.excludes.is_empty()) {
                found.push(PreflightError::EmptyRule { rule: name.clone() });
                continue;
            }
            self.bind_definition("option-rules", name, rule, keep, found)?;
            if rule
                .when
                .iter()
                .all(|(role, id)| choices.get(role) == Some(id))
            {
                let condition = rule
                    .when
                    .iter()
                    .map(|(role, id)| format!("{role}={id}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                for (role, id) in &rule.requires {
                    if choices.get(role) != Some(id) {
                        found.push(PreflightError::MissingRequired {
                            rule: name.clone(),
                            role: role.clone(),
                            required: id.clone(),
                            selected: choices.get(role).cloned(),
                            condition: condition.clone(),
                        });
                    }
                }
                for (role, id) in &rule.excludes {
                    if choices.get(role) == Some(id) {
                        found.push(PreflightError::ExcludedOption {
                            rule: name.clone(),
                            role: role.clone(),
                            part: id.clone(),
                            condition: condition.clone(),
                        });
                    }
                }
                result.used_rules.insert(name.clone(), json!(rule));
            }
        }
        Ok(result)
    }
}
