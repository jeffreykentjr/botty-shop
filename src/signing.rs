//! Signing keys and the signers a project trusts. A private key lives in a
//! keys directory outside every project. `botty.json` pins each trusted
//! signer's public key and roles, and every logged transaction is signed by
//! the acting key over its hash.
use crate::refusal::{refusal, refuse_unless};
use anyhow::{Context, Result};
use ed25519_dalek::{Signature, Signer as _, SigningKey, VerifyingKey};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// The role that may change the signers or the release policy.
pub const RELEASE_MANAGER: &str = "release-manager";

/// The commands that may change the signers or the release policy.
pub const CATALOG_AUTHORITY: [&str; 3] = ["trust", "untrust", "policy"];

/// One trusted signer as `botty.json` pins it under `signers`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Signer {
    /// Ed25519 public key as 64 hex digits.
    pub public_key: String,
    /// Roles such as maker, inspector, release-manager or packager. A
    /// requirement's approver_role and a concession's role name one of these.
    #[serde(default)]
    pub roles: BTreeSet<String>,
}

pub type Signers = BTreeMap<String, Signer>;

/// A private signing key and the signer name it acts as.
pub struct Key {
    pub name: String,
    signing: SigningKey,
}

impl Key {
    pub fn public_key(&self) -> String {
        hex::encode(self.signing.verifying_key().to_bytes())
    }

    /// Sign a transaction hash given as hex.
    pub fn sign(&self, hash: &str) -> Result<String> {
        let bytes = hex::decode(hash).context("Transaction hash is not hex")?;
        Ok(hex::encode(self.signing.sign(&bytes).to_bytes()))
    }

    /// Sign arbitrary bytes, such as a DSSE envelope's pre-authentication
    /// encoding.
    pub fn sign_bytes(&self, message: &[u8]) -> Vec<u8> {
        self.signing.sign(message).to_bytes().to_vec()
    }

    /// A fresh key that is never written anywhere, for tests.
    #[cfg(test)]
    pub fn generate(name: &str) -> Self {
        let mut seed = [0u8; 32];
        getrandom::fill(&mut seed).unwrap();
        Self {
            name: name.into(),
            signing: SigningKey::from_bytes(&seed),
        }
    }
}

/// `BOTTY_SHOP_KEYS`, else `botty-shop/keys` in the user's config directory.
pub fn keys_dir() -> Result<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(dir) = set("BOTTY_SHOP_KEYS") {
        return Ok(PathBuf::from(dir));
    }
    let config = set("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| set("HOME").map(|home| PathBuf::from(home).join(".config")))
        .context("Set BOTTY_SHOP_KEYS or HOME to locate signing keys")?;
    Ok(config.join("botty-shop").join("keys"))
}

/// A signer name is also its key's file name.
pub fn check_name(name: &str) -> Result<()> {
    refuse_unless!(
        !name.is_empty()
            && name.len() <= 64
            && name.trim() == name
            && !name.starts_with('.')
            && !name
                .chars()
                .any(|c| c.is_control() || c == '/' || c == '\\'),
        "invalid-signer-name",
        json!({"signer": name}),
        "Invalid signer name {name:?}: use up to 64 characters without slashes or a leading dot"
    );
    Ok(())
}

fn key_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.key"))
}

/// Create a key in `dir` and return its public key.
pub fn create(dir: &Path, name: &str) -> Result<String> {
    check_name(name)?;
    let path = key_path(dir, name);
    refuse_unless!(
        !path.exists(),
        "key-exists",
        json!({"signer": name, "path": path}),
        "A key named {name} already exists at {}",
        path.display()
    );
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
        builder.mode(0o700);
        options.mode(0o600);
    }
    builder.create(dir)?;
    let mut seed = [0u8; 32];
    getrandom::fill(&mut seed).map_err(|e| anyhow::anyhow!("No system randomness: {e}"))?;
    let mut file = options.open(&path)?;
    file.write_all(format!("{}\n", hex::encode(seed)).as_bytes())?;
    file.sync_all()?;
    let key = Key {
        name: name.into(),
        signing: SigningKey::from_bytes(&seed),
    };
    Ok(key.public_key())
}

/// Load the key named `name` from `dir`.
pub fn load(dir: &Path, name: &str) -> Result<Key> {
    check_name(name)?;
    let path = key_path(dir, name);
    let Ok(text) = fs::read_to_string(&path) else {
        return Err(refusal(
            "unknown-key",
            format!(
                "No signing key named {name} in {}; create one with `botty-shop key new {name:?}`",
                dir.display()
            ),
            json!({"signer": name, "keys": dir}),
        ));
    };
    let seed: [u8; 32] = hex::decode(text.trim())
        .ok()
        .and_then(|b| b.try_into().ok())
        .with_context(|| format!("{} is not a signing key", path.display()))?;
    Ok(Key {
        name: name.into(),
        signing: SigningKey::from_bytes(&seed),
    })
}

/// Check that a public key is 64 hex digits naming a valid Ed25519 point.
pub fn check_public_key(public_key: &str) -> Result<()> {
    refuse_unless!(
        verifying_key(public_key).is_some(),
        "invalid-public-key",
        json!({"public_key": public_key}),
        "{public_key:?} is not an Ed25519 public key in hex"
    );
    Ok(())
}

fn verifying_key(public_key: &str) -> Option<VerifyingKey> {
    let bytes: [u8; 32] = hex::decode(public_key).ok()?.try_into().ok()?;
    VerifyingKey::from_bytes(&bytes).ok()
}

/// Whether `signature` is the signature of `public_key` over the hex `hash`.
pub fn verify(public_key: &str, hash: &str, signature: &str) -> bool {
    let (Some(key), Ok(message), Ok(signature)) = (
        verifying_key(public_key),
        hex::decode(hash),
        hex::decode(signature),
    ) else {
        return false;
    };
    let Ok(signature) = <[u8; 64]>::try_from(signature) else {
        return false;
    };
    key.verify_strict(&message, &Signature::from_bytes(&signature))
        .is_ok()
}

/// Whether `signature` is the signature of `public_key` over `message`.
pub fn verify_bytes(public_key: &str, message: &[u8], signature: &[u8]) -> bool {
    let (Some(key), Ok(signature)) = (verifying_key(public_key), <[u8; 64]>::try_from(signature))
    else {
        return false;
    };
    key.verify_strict(message, &Signature::from_bytes(&signature))
        .is_ok()
}

/// The signers a catalog pins.
pub fn pinned(catalog: &Value) -> Result<Signers> {
    match catalog.get("signers") {
        None | Some(Value::Null) => Ok(Signers::new()),
        Some(v) => serde_json::from_value(v.clone()).context("Invalid signers in botty.json"),
    }
}

/// Admit a signer to a transaction that moves the catalog from `prior`, the
/// one in force before it, to `next`, the one it records. The signers in
/// force are `prior`'s; a project's first signers pin themselves in `next`.
/// Changing the signers or the release policy takes the release-manager
/// role and one of the commands in [`CATALOG_AUTHORITY`], so a hand edit to
/// either is never logged by an unrelated write. Returns the signer's entry.
pub fn admit(
    prior: Option<&Value>,
    next: Option<&Value>,
    action: &str,
    name: &str,
    public_key: &str,
) -> Result<Signer> {
    let before = prior.map(pinned).transpose()?.unwrap_or_default();
    let in_force = if before.is_empty() {
        next.map(pinned).transpose()?.unwrap_or_default()
    } else {
        before.clone()
    };
    refuse_unless!(
        !in_force.is_empty(),
        "no-signers",
        json!({"signer": name}),
        "botty.json pins no trusted signers; pin the first with `botty-shop trust`"
    );
    let entry = in_force.get(name).ok_or_else(|| {
        refusal(
            "untrusted-signer",
            format!("{name} is not a trusted signer of this project"),
            json!({"signer": name, "trusted": in_force.keys().collect::<Vec<_>>()}),
        )
    })?;
    refuse_unless!(
        entry.public_key == public_key,
        "untrusted-signer",
        json!({"signer": name, "public_key": public_key, "pinned": entry.public_key}),
        "{name} signed with a key botty.json does not pin for {name}"
    );
    let field = |c: Option<&Value>, k: &str| c.and_then(|c| c.get(k)).cloned().unwrap_or_default();
    let changed = next.is_some()
        && (field(prior, "signers") != field(next, "signers")
            || field(prior, "policy") != field(next, "policy"));
    refuse_unless!(
        before.is_empty() || !changed || CATALOG_AUTHORITY.contains(&action),
        "catalog-drift",
        json!({"signer": name, "action": action, "allowed": CATALOG_AUTHORITY}),
        "botty.json's signers or policy changed outside `trust`, `untrust` and `policy`; {action} does not log that change"
    );
    let keeps_a_release_manager = next
        .map(pinned)
        .transpose()?
        .is_none_or(|after| after.values().any(|s| s.roles.contains(RELEASE_MANAGER)));
    refuse_unless!(
        before.is_empty() || keeps_a_release_manager,
        "last-release-manager",
        json!({"signer": name}),
        "Once signers are pinned, botty.json must keep a signer with the {RELEASE_MANAGER} role"
    );
    refuse_unless!(
        before.is_empty() || !changed || entry.roles.contains(RELEASE_MANAGER),
        "lacks-authority",
        json!({"signer": name, "role": RELEASE_MANAGER}),
        "Changing the signers or the release policy takes the {RELEASE_MANAGER} role, which {name} lacks"
    );
    Ok(entry.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_sign_and_verify() {
        let dir = tempfile::tempdir().unwrap();
        let public = create(dir.path(), "lea").unwrap();
        let key = load(dir.path(), "lea").unwrap();
        assert_eq!(key.public_key(), public);
        let hash = "ab".repeat(32);
        let signature = key.sign(&hash).unwrap();
        assert!(verify(&public, &hash, &signature));
        assert!(!verify(&public, &"cd".repeat(32), &signature));
        let other = Key::generate("lea");
        assert!(!verify(&other.public_key(), &hash, &signature));
        let err = create(dir.path(), "lea").unwrap_err();
        assert_eq!(
            err.downcast_ref::<crate::refusal::Refusal>().unwrap().code,
            "key-exists"
        );
        for bad in ["", "../x", ".hidden", " lea"] {
            assert!(check_name(bad).is_err(), "{bad:?}");
        }
    }

    /// Key files and signatures keep their format across ed25519-dalek
    /// versions: RFC 8032 section 7.1, test 2, loaded from a key file.
    #[test]
    fn key_files_sign_rfc_8032_vectors() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("rfc.key"),
            "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb\n",
        )
        .unwrap();
        let key = load(dir.path(), "rfc").unwrap();
        let public = "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c";
        let signature = concat!(
            "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da",
            "085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
        );
        assert_eq!(key.public_key(), public);
        assert_eq!(key.sign("72").unwrap(), signature);
        assert!(verify(public, "72", signature));
        assert_eq!(hex::encode(key.sign_bytes(&[0x72])), signature);
    }

    #[test]
    fn admission_follows_the_signers_in_force() {
        let ana = Key::generate("ana");
        let lea = Key::generate("lea");
        let catalog = |signers: Value, required: &[&str]| json!({"signers": signers, "policy": {"required": required}});
        let first = catalog(
            json!({"ana": {"public_key": ana.public_key(), "roles": [RELEASE_MANAGER]}}),
            &[],
        );
        let code = |r: Result<Signer>| {
            r.unwrap_err()
                .downcast_ref::<crate::refusal::Refusal>()
                .unwrap()
                .code
        };
        // The first signers pin themselves.
        admit(None, Some(&first), "trust", "ana", &ana.public_key()).unwrap();
        assert_eq!(
            code(admit(
                None,
                Some(&json!({})),
                "init",
                "ana",
                &ana.public_key()
            )),
            "no-signers"
        );
        // A signer added in the same transaction is not yet in force.
        let both = catalog(
            json!({"ana": {"public_key": ana.public_key(), "roles": [RELEASE_MANAGER]},
                "lea": {"public_key": lea.public_key(), "roles": ["inspector"]}}),
            &[],
        );
        assert_eq!(
            code(admit(
                Some(&first),
                Some(&both),
                "trust",
                "lea",
                &lea.public_key()
            )),
            "untrusted-signer"
        );
        admit(Some(&first), Some(&both), "trust", "ana", &ana.public_key()).unwrap();
        // A key the catalog does not pin for the name is refused.
        assert_eq!(
            code(admit(
                Some(&both),
                None,
                "evidence",
                "lea",
                &ana.public_key()
            )),
            "untrusted-signer"
        );
        // Only a release manager changes the policy or the signers.
        let stricter = catalog(both["signers"].clone(), &["car.engine"]);
        assert_eq!(
            code(admit(
                Some(&both),
                Some(&stricter),
                "policy",
                "lea",
                &lea.public_key()
            )),
            "lacks-authority"
        );
        admit(
            Some(&both),
            Some(&stricter),
            "policy",
            "ana",
            &ana.public_key(),
        )
        .unwrap();
        admit(
            Some(&both),
            Some(&both),
            "evidence",
            "lea",
            &lea.public_key(),
        )
        .unwrap();
        // A hand edit to the policy is not logged by an unrelated write, even
        // a release manager's.
        assert_eq!(
            code(admit(
                Some(&both),
                Some(&stricter),
                "propose",
                "ana",
                &ana.public_key()
            )),
            "catalog-drift"
        );
    }

    /// A release manager logs a catalog with no signers through `policy`.
    /// That transaction is refused, so the next writer cannot pin itself.
    #[test]
    fn emptying_the_signers_is_refused() {
        let pinned = json!({"signers": {"ana": {"public_key": "k1", "roles": [RELEASE_MANAGER]}},
            "policy": {"required": []}});
        let emptied = json!({"policy": {"required": []}});
        let err = admit(Some(&pinned), Some(&emptied), "policy", "ana", "k1").unwrap_err();
        assert_eq!(
            err.downcast_ref::<crate::refusal::Refusal>().unwrap().code,
            "last-release-manager"
        );
        let no_manager = json!({"signers": {"ana": {"public_key": "k1", "roles": ["inspector"]}},
            "policy": {"required": []}});
        assert!(admit(Some(&pinned), Some(&no_manager), "trust", "ana", "k1").is_err());
    }
}
