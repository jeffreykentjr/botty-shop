//! `policy` and `add-part`: the two catalog edits a maker would otherwise make
//! by hand. Each rewrites botty.json atomically in sorted-key form under the
//! ledger's write lock, and the transaction logs the catalog it wrote.
use super::*;
use crate::refusal::{refusal, refuse_unless};

#[derive(Debug, Default, clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PolicyEdit {
    /// Require a live accepted decision on this scope before publishing.
    #[arg(long)]
    #[serde(default)]
    require: Vec<String>,
    /// Stop requiring a scope.
    #[arg(long)]
    #[serde(default)]
    unrequire: Vec<String>,
    /// Give an author a role: AUTHOR=ROLE.
    #[arg(long)]
    #[serde(default)]
    role: Vec<String>,
    /// Name the role that may grant concessions on a scope: SCOPE=ROLE.
    #[arg(long)]
    #[serde(default)]
    concession: Vec<String>,
    /// Set one condition of a requirement: SCOPE.KEY=VALUE, where KEY is revision,
    /// camera, lighting, fit_plan, approver_role, loaded or independent.
    #[arg(long)]
    #[serde(default)]
    condition: Vec<String>,
}

impl PolicyEdit {
    /// Whether this request changes the policy.
    pub fn edits(&self) -> bool {
        !(self.require.is_empty()
            && self.unrequire.is_empty()
            && self.role.is_empty()
            && self.concession.is_empty()
            && self.condition.is_empty())
    }
}

#[derive(Debug, clap::Args, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PartSpec {
    /// Part revision, such as tire.tall@1.
    name: String,
    /// GLB or glTF file in the project.
    #[arg(long)]
    file: String,
    /// Node whose subtree is the part; omit to use the whole scene.
    #[arg(long)]
    node: Option<String>,
    /// Copy the kind and forward direction of an existing revision.
    #[arg(long, conflicts_with = "kind")]
    like: Option<String>,
    /// Part kind, such as tire or body.
    #[arg(long)]
    kind: Option<String>,
    /// Supplier forward direction: -Z (the default) or +Z.
    #[arg(long, allow_hyphen_values = true)]
    forward: Option<String>,
}

/// `KEY=VALUE`, split at the first `=`.
fn pair<'a>(flag: &str, given: &'a str) -> Result<(&'a str, &'a str)> {
    given
        .split_once('=')
        .filter(|(k, v)| !k.is_empty() && !v.is_empty())
        .with_context(|| format!("--{flag} takes KEY=VALUE, not {given:?}"))
}

impl Session {
    /// botty.json as a JSON value, read fresh for an edit.
    pub(super) fn catalog_value(&self) -> Result<Value> {
        let path = self.root.join("botty.json");
        let bytes =
            fs::read(&path).with_context(|| format!("Missing catalog {}", path.display()))?;
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Check an edited catalog against the schema, then replace botty.json
    /// with it in one rename.
    pub(super) fn write_catalog(&self, value: &Value) -> Result<()> {
        serde_json::from_value::<Catalog>(value.clone()).map_err(|e| {
            PreflightReport::from(PreflightError::InvalidCatalog {
                detail: e.to_string(),
            })
        })?;
        let mut text = serde_json::to_string_pretty(value)?;
        text.push('\n');
        let mut temp = tempfile::NamedTempFile::new_in(&self.root)?;
        temp.write_all(text.as_bytes())?;
        temp.as_file().sync_all()?;
        temp.persist(self.root.join("botty.json"))?;
        fs::File::open(&self.root)?.sync_all()?;
        Ok(())
    }

    pub(super) fn policy(&self, edit: PolicyEdit) -> Result<Value> {
        if !edit.edits() {
            return Ok(serde_json::to_value(self.catalog()?.policy)?);
        }
        let mut catalog = self.catalog_value()?;
        let policy = catalog
            .as_object_mut()
            .context("Invalid catalog")?
            .entry("policy")
            .or_insert_with(|| json!({"required": []}));
        let required = policy["required"].as_array().cloned().unwrap_or_default();
        let mut scopes: BTreeSet<String> = required
            .iter()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect();
        scopes.extend(edit.require.iter().cloned());
        for scope in &edit.unrequire {
            scopes.remove(scope);
        }
        policy["required"] = json!(scopes);
        for given in &edit.role {
            let (author, role) = pair("role", given)?;
            let roles = &mut policy["roles"][author];
            let mut set: BTreeSet<String> =
                serde_json::from_value(roles.take()).unwrap_or_default();
            set.insert(role.to_owned());
            *roles = json!(set);
        }
        for given in &edit.concession {
            let (scope, role) = pair("concession", given)?;
            policy["concessions"][scope] = json!(role);
        }
        for given in &edit.condition {
            let (path, value) = pair("condition", given)?;
            let (scope, key) = path
                .rsplit_once('.')
                .with_context(|| format!("--condition takes SCOPE.KEY=VALUE, not {given:?}"))?;
            let value = match key {
                "loaded" | "independent" => match value {
                    "true" => json!(true),
                    "false" => json!(false),
                    _ => anyhow::bail!("{key} is true or false, not {value:?}"),
                },
                "revision" | "camera" | "lighting" | "fit_plan" | "approver_role" => json!(value),
                _ => anyhow::bail!(
                    "Unknown requirement condition {key}: use revision, camera, lighting, fit_plan, approver_role, loaded or independent"
                ),
            };
            policy["requirements"][scope][key] = value;
        }
        let policy = policy.clone();
        self.write_catalog(&catalog)?;
        Ok(policy)
    }

    pub(super) fn add_part(&self, spec: PartSpec) -> Result<Value> {
        let PartSpec {
            name,
            file,
            node,
            like,
            kind,
            forward,
        } = spec;
        ensure!(
            name.contains('@') && slug_ok(&name.replace(['.', '@'], "-")),
            "Part revisions are named like tire.tall@1, not {name:?}"
        );
        let mut catalog = self.catalog_value()?;
        let mut part = match (&like, &kind) {
            (Some(like), None) => {
                let model = catalog["parts"]
                    .get(like)
                    .with_context(|| format!("Unknown part revision {like}"))?;
                let mut part = json!({"kind": model["kind"]});
                if !model["forward"].is_null() {
                    part["forward"] = model["forward"].clone();
                }
                part
            }
            (None, Some(kind)) => json!({"kind": kind}),
            _ => {
                anyhow::bail!("Give the part a kind with --kind K or copy one with --like REVISION")
            }
        };
        if let Some(forward) = forward {
            ensure!(
                forward == "+Z" || forward == "-Z",
                "--forward is +Z or -Z, not {forward:?}"
            );
            part["forward"] = json!(forward);
        }
        part["source"] = match &node {
            Some(node) => json!({"type": "subtree", "file": file, "node": node}),
            None => json!({"type": "whole", "file": file}),
        };
        self.local(&file)?;
        let scene = self.worker(json!({"inspect": file}), None)?;
        if let Some(node) = &node {
            ensure!(
                scene["nodes"]
                    .as_array()
                    .is_some_and(|ns| ns.iter().any(|n| n == node.as_str())),
                "{file} has no node {node}; its nodes are {}",
                scene["nodes"]
                    .as_array()
                    .map(|ns| ns
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", "))
                    .unwrap_or_default()
            );
        }
        let files = scene["files"].as_object().context("Missing file digests")?;
        let mut pinned = Vec::new();
        for (path, sha) in files {
            match catalog["pins"].get(path) {
                Some(old) => refuse_unless!(
                    old == sha,
                    "pin-mismatch",
                    json!({"file": path, "pinned": old, "sha256": sha}),
                    "botty.json pins {path} at {}, but the file now hashes to {}; a changed file needs a new path",
                    old.as_str().unwrap_or("").get(..7).unwrap_or(""),
                    sha.as_str().unwrap_or("").get(..7).unwrap_or("")
                ),
                None => {
                    catalog["pins"][path] = sha.clone();
                    pinned.push(path.clone());
                }
            }
        }
        let added = match catalog["parts"].get(&name) {
            Some(existing) if *existing == part => false,
            Some(_) => {
                return Err(refusal(
                    "part-redefined",
                    format!(
                        "botty.json already defines {name} differently; a changed part needs a new revision"
                    ),
                    json!({"part": name}),
                ));
            }
            None => {
                catalog["parts"][&name] = part.clone();
                true
            }
        };
        if added || !pinned.is_empty() {
            self.write_catalog(&catalog)?;
        }
        Ok(json!({"part":name,"definition":part,"added":added,"pinned":pinned,"files":files}))
    }
}
