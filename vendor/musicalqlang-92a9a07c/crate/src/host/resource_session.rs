use super::resource_checkpoint;
use crate::ir::MAX_EXACT_STATE_BYTES;
use crate::sample_bank::{PreparedSampleBank, PreparedSampleLease};
use crate::table_resource::sha256;

const VERSION: &str = "musicalq-resource-session 1";
const DIGEST_BYTES: usize = 64;

pub struct ResourceSession<'a> {
    recipe: &'a [u8],
    checkpoint: &'a [u8],
    family: &'a str,
    library_digest: &'a str,
    lease_digest: &'a str,
}

impl<'a> ResourceSession<'a> {
    pub fn pack(lease: &PreparedSampleLease, checkpoint: &[u8]) -> Result<Vec<u8>, String> {
        let recipe = lease
            .recipe_bytes()
            .map_err(|error| format!("sample lease recipe: {error:?}"))?;
        let (_, _, digest) = checkpoint_binding(checkpoint)?;
        if digest != lease.digest() {
            return Err("resource checkpoint belongs to a different lease".into());
        }

        let header = format!(
            "{VERSION}\nrecipe-bytes {}\ncheckpoint-bytes {}\npayload\n",
            recipe.len(),
            checkpoint.len()
        );
        let size = header
            .len()
            .checked_add(recipe.len())
            .and_then(|value| value.checked_add(checkpoint.len()))
            .and_then(|value| value.checked_add(DIGEST_BYTES))
            .ok_or("resource session extent overflow")?;
        let mut result = Vec::new();
        result
            .try_reserve_exact(size)
            .map_err(|error| format!("resource session allocation: {error}"))?;
        result.extend_from_slice(header.as_bytes());
        result.extend_from_slice(&recipe);
        result.extend_from_slice(checkpoint);
        let digest = sha256(&result);
        result.extend_from_slice(digest.as_bytes());
        Ok(result)
    }

    pub fn parse(bytes: &'a [u8]) -> Result<Self, String> {
        let mut payload = bytes;
        if line(&mut payload)? != VERSION {
            return Err("expected resource session version 1".into());
        }
        let recipe_size = extent(&mut payload, "recipe-bytes ")?;
        let checkpoint_size = extent(&mut payload, "checkpoint-bytes ")?;
        if line(&mut payload)? != "payload" {
            return Err("expected resource session payload marker".into());
        }
        let sections = recipe_size
            .checked_add(checkpoint_size)
            .ok_or("resource session extent overflow")?;
        let complete = sections
            .checked_add(DIGEST_BYTES)
            .ok_or("resource session extent overflow")?;
        if recipe_size == 0 || payload.len() != complete {
            return Err("resource session length differs".into());
        }
        verify_digest(bytes, "resource session content digest differs")?;
        let recipe = &payload[..recipe_size];
        let checkpoint = &payload[recipe_size..sections];
        let (family, library_digest, lease_digest) = checkpoint_binding(checkpoint)?;
        Ok(Self {
            recipe,
            checkpoint,
            family,
            library_digest,
            lease_digest,
        })
    }

    pub fn bind_bank(&self, bank: &PreparedSampleBank) -> Result<PreparedSampleLease, String> {
        let lease = bank
            .bind_recorded_recipe(self.recipe)
            .map_err(|error| format!("sample lease recipe: {error:?}"))?;
        if lease.digest() != self.lease_digest {
            return Err("resource checkpoint belongs to a different lease".into());
        }
        Ok(lease)
    }

    pub fn recipe_bytes(&self) -> &'a [u8] {
        self.recipe
    }
    pub fn checkpoint_bytes(&self) -> &'a [u8] {
        self.checkpoint
    }
    pub fn family(&self) -> &'a str {
        self.family
    }
    pub fn library_digest(&self) -> &'a str {
        self.library_digest
    }
}

fn checkpoint_binding(mut bytes: &[u8]) -> Result<(&str, &str, &str), String> {
    let original = bytes;
    if line(&mut bytes)? != resource_checkpoint::VERSION {
        return Err("expected native resource checkpoint version 1".into());
    }
    let family = field(&mut bytes, "family ")?;
    if !matches!(family, "sample-bank" | "sample-bank+scratch") {
        return Err("resource session requires a sample-bank checkpoint".into());
    }
    let library = digest(&mut bytes, "library-sha256 ")?;
    digest(&mut bytes, "lowering-sha256 ")?;
    let words = extent(&mut bytes, "state-words ")?;
    let lease = digest(&mut bytes, "lease-sha256 ")?;
    if line(&mut bytes)? != "payload"
        || !(4..=MAX_EXACT_STATE_BYTES / 4).contains(&words)
        || bytes.len() != 4 * words + DIGEST_BYTES
    {
        return Err("resource checkpoint extent differs".into());
    }
    verify_digest(original, "resource checkpoint content digest differs")?;
    Ok((family, library, lease))
}

fn line<'a>(bytes: &mut &'a [u8]) -> Result<&'a str, String> {
    let end = bytes
        .iter()
        .position(|&byte| byte == b'\n')
        .ok_or("incomplete resource header")?;
    let (head, rest) = bytes.split_at(end);
    *bytes = &rest[1..];
    std::str::from_utf8(head).map_err(|_| "resource header must be UTF-8".into())
}

fn field<'a>(bytes: &mut &'a [u8], prefix: &str) -> Result<&'a str, String> {
    line(bytes)?
        .strip_prefix(prefix)
        .ok_or_else(|| format!("expected resource header field {}", prefix.trim_end()))
}

fn extent(bytes: &mut &[u8], prefix: &str) -> Result<usize, String> {
    let text = field(bytes, prefix)?;
    if text.is_empty()
        || (text.len() > 1 && text.starts_with('0'))
        || !text.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Err("noncanonical resource extent".into());
    }
    text.parse().map_err(|_| "resource extent overflow".into())
}

fn digest<'a>(bytes: &mut &'a [u8], prefix: &str) -> Result<&'a str, String> {
    let text = field(bytes, prefix)?;
    if text.len() != DIGEST_BYTES
        || !text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
    {
        return Err("noncanonical resource digest".into());
    }
    Ok(text)
}

fn verify_digest(bytes: &[u8], message: &str) -> Result<(), String> {
    let (body, trailer) = bytes
        .split_last_chunk::<DIGEST_BYTES>()
        .ok_or("incomplete resource digest")?;
    if sha256(body).as_bytes() != trailer {
        return Err(message.into());
    }
    Ok(())
}
