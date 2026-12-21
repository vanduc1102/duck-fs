use super::*;
use lazy_static::lazy_static;

pub(super) const REALM: &str = "DUCK-FS";
/// How long a Digest nonce is accepted. Expired nonces are answered with
/// `stale=true` so clients can retry transparently with a fresh nonce.
pub(super) const DIGEST_AUTH_TIMEOUT: u32 = 60 * 60; // 1 hour
/// Upper bound on the number of tracked `(nonce, user)` replay counters. Only
/// authenticated clients can add entries, and expired entries are pruned, but
/// the cap keeps a long-running server's memory use predictable.
const MAX_NONCE_COUNTS: usize = 10_000;

lazy_static! {
    pub(super) static ref NONCESTARTHASH: Context = {
        let mut h = Context::new();
        h.consume(Uuid::new_v4().as_bytes());
        h.consume(std::process::id().to_be_bytes());
        h
    };
    /// Highest `nc` seen for each `(nonce, user)` pair, together with the unix
    /// time at which the entry can be dropped. Digest replay protection relies
    /// on this table: a nonce may be used many times (with increasing counts),
    /// but the same count must never be accepted twice.
    static ref NONCE_COUNTS: Mutex<HashMap<(String, String), (u32, u64)>> =
        Mutex::new(HashMap::new());
}

pub fn www_authenticate(res: &mut Response, args: &Args, stale: bool) -> Result<()> {
    if args.auth.use_hashed_password {
        let basic = HeaderValue::from_str(&format!("Basic realm=\"{REALM}\""))?;
        res.headers_mut().insert(WWW_AUTHENTICATE, basic);
    } else {
        let nonce = create_nonce()?;
        let stale = if stale { ", stale=true" } else { "" };
        let digest = HeaderValue::from_str(&format!(
            "Digest realm=\"{REALM}\", nonce=\"{nonce}\", qop=\"auth\"{stale}"
        ))?;
        let basic = HeaderValue::from_str(&format!("Basic realm=\"{REALM}\""))?;
        res.headers_mut().append(WWW_AUTHENTICATE, digest);
        res.headers_mut().append(WWW_AUTHENTICATE, basic);
    }
    Ok(())
}

pub fn get_auth_user(authorization: &HeaderValue) -> Option<String> {
    if let Some(value) = strip_prefix(authorization.as_bytes(), b"Basic ") {
        let value: Vec<u8> = STANDARD.decode(value).ok()?;
        let parts: Vec<&str> = std::str::from_utf8(&value).ok()?.split(':').collect();
        Some(parts[0].to_string())
    } else if let Some(value) = strip_prefix(authorization.as_bytes(), b"Digest ") {
        let digest_map = to_headermap(value).ok()?;
        let username = digest_map.get(b"username".as_ref())?;
        std::str::from_utf8(username).map(|v| v.to_string()).ok()
    } else {
        None
    }
}

/// Result of checking an `Authorization` header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthResult {
    /// Credentials are valid for this request.
    Valid,
    /// Credentials are valid, but the Digest nonce has expired. The client
    /// should retry with a fresh nonce without re-prompting the user.
    Stale,
    /// Credentials are missing, malformed, forged, or replayed.
    Invalid,
}

pub fn check_auth(
    authorization: &HeaderValue,
    method: &str,
    request_target: &str,
    auth_user: &str,
    auth_pass: &str,
) -> AuthResult {
    if let Some(value) = strip_prefix(authorization.as_bytes(), b"Basic ") {
        let Some(value) = STANDARD.decode(value).ok() else {
            return AuthResult::Invalid;
        };
        let Some((user, pass)) = std::str::from_utf8(&value)
            .ok()
            .and_then(|v| v.split_once(':'))
        else {
            return AuthResult::Invalid;
        };

        if user != auth_user {
            return AuthResult::Invalid;
        }

        if auth_pass.starts_with("$6$") {
            if sha_crypt::ShaCrypt::SHA512
                .verify_password(pass.as_bytes(), auth_pass)
                .is_ok()
            {
                return AuthResult::Valid;
            }
        } else if pass == auth_pass {
            return AuthResult::Valid;
        }

        AuthResult::Invalid
    } else if let Some(value) = strip_prefix(authorization.as_bytes(), b"Digest ") {
        check_digest_auth(value, method, request_target, auth_user, auth_pass)
            .unwrap_or(AuthResult::Invalid)
    } else {
        AuthResult::Invalid
    }
}

/// Verify a Digest `Authorization` header. Returns `None` for malformed input;
/// `check_auth` maps that to [`AuthResult::Invalid`].
pub(super) fn check_digest_auth(
    value: &[u8],
    method: &str,
    request_target: &str,
    auth_user: &str,
    auth_pass: &str,
) -> Option<AuthResult> {
    let digest_map = to_headermap(value).ok()?;
    let username = digest_map
        .get(b"username".as_ref())
        .and_then(|b| std::str::from_utf8(b).ok())?;
    let nonce = digest_map.get(b"nonce".as_ref())?;
    let user_response = digest_map.get(b"response".as_ref())?;
    let uri = digest_map.get(b"uri".as_ref())?;

    // RFC 7616 §3.4.6: the `uri` directive must designate the resource
    // actually being requested. Without this check a captured header would
    // authenticate a request for any other path that uses the same method.
    if std::str::from_utf8(uri).ok()? != request_target {
        return Some(AuthResult::Invalid);
    }
    if auth_user != username {
        return Some(AuthResult::Invalid);
    }

    // `Ok(false)` means the nonce is authentic but expired. The response is
    // still verified below so an expired nonce can be answered with
    // `stale=true` instead of forcing the client to prompt the user again.
    let nonce_valid = match validate_nonce(nonce) {
        Ok(v) => v,
        Err(_) => return Some(AuthResult::Invalid),
    };

    let mut h = Context::new();
    h.consume(format!("{auth_user}:{REALM}:{auth_pass}").as_bytes());
    let auth_pass = format!("{:x}", h.finalize());

    let mut ha = Context::new();
    ha.consume(method);
    ha.consume(b":");
    ha.consume(uri);
    let ha = format!("{:x}", ha.finalize());

    let qop = *digest_map.get(b"qop".as_ref())?;
    if qop != b"auth" && qop != b"auth-int" {
        return Some(AuthResult::Invalid);
    }
    // `nc` and `cnonce` are mandatory for qop=auth (RFC 7616 §3.4.1) and are
    // what let the server detect replays below.
    let nc = digest_map.get(b"nc".as_ref())?;
    let cnonce = digest_map.get(b"cnonce".as_ref())?;

    let mut c = Context::new();
    c.consume(&auth_pass);
    c.consume(b":");
    c.consume(nonce);
    c.consume(b":");
    c.consume(nc);
    c.consume(b":");
    c.consume(cnonce);
    c.consume(b":");
    c.consume(qop);
    c.consume(b":");
    c.consume(&*ha);
    let correct_response = format!("{:x}", c.finalize());

    if correct_response.as_bytes() != *user_response {
        return Some(AuthResult::Invalid);
    }

    if !nonce_valid {
        // The digest is valid but the nonce is too old. A compliant client
        // retries with the fresh nonce and does not re-prompt the user. Do not
        // record `nc` for a dead nonce.
        return Some(AuthResult::Stale);
    }

    // Only record the nonce count once the response has been verified, so
    // unauthenticated clients cannot grow the table.
    if !record_nonce_count(std::str::from_utf8(nonce).ok()?, auth_user, nc) {
        return Some(AuthResult::Invalid);
    }
    Some(AuthResult::Valid)
}

/// Remember the highest `nc` seen for `(nonce, user)` and reject values that
/// were already used. Digest `nc` is an 8-digit hexadecimal counter that must
/// strictly increase for a given nonce; seeing the same value twice means the
/// Authorization header was replayed (RFC 7616 §3.2.2). Returns `false` for
/// malformed or replayed counts.
pub(super) fn record_nonce_count(nonce: &str, user: &str, nc: &[u8]) -> bool {
    if nc.len() != 8 || !nc.iter().all(u8::is_ascii_hexdigit) {
        return false;
    }
    let Ok(nc) = std::str::from_utf8(nc) else {
        return false;
    };
    let Ok(nc) = u32::from_str_radix(nc, 16) else {
        return false;
    };

    let now = unix_now().as_secs();
    let expires = now.saturating_add(DIGEST_AUTH_TIMEOUT as u64);
    let mut nonce_counts = NONCE_COUNTS.lock().unwrap();
    if nonce_counts.len() >= MAX_NONCE_COUNTS {
        nonce_counts.retain(|_, (_, expires)| *expires > now);
        // `retain` cannot make room if every tracked nonce is still fresh;
        // dropping all state is preferable to unbounded memory growth.
        if nonce_counts.len() >= MAX_NONCE_COUNTS {
            nonce_counts.clear();
        }
    }
    let key = (nonce.to_string(), user.to_string());
    match nonce_counts.get_mut(&key) {
        Some((count, _)) => {
            if nc <= *count {
                return false;
            }
            *count = nc;
            true
        }
        None => {
            nonce_counts.insert(key, (nc, expires));
            true
        }
    }
}

pub(super) fn derive_secret_key(user: &str, pass: &str) -> SigningKey {
    let mut hasher = Sha256::new();
    hasher.update(format!("{user}:{pass}").as_bytes());
    let hash = hasher.finalize();
    SigningKey::from_bytes(&hash.into())
}

/// Layout of a digest nonce: 8 hex digits of time, 16 hex digits of randomness
/// and 26 hex digits of HMAC. The random part keeps every challenge unique,
/// which matters because replay counters are tracked per nonce while clients
/// restart `nc` at 1 for each new challenge.
pub(super) const NONCE_TIME_LEN: usize = 8;
pub(super) const NONCE_RANDOM_LEN: usize = 16;
pub(super) const NONCE_HASH_LEN: usize = 26;
pub(super) const NONCE_HASH_OFFSET: usize = NONCE_TIME_LEN + NONCE_RANDOM_LEN;
pub(super) const NONCE_LEN: usize = NONCE_HASH_OFFSET + NONCE_HASH_LEN;

/// Check if a nonce is still valid.
/// Return an error if it was never valid
pub(super) fn validate_nonce(nonce: &[u8]) -> Result<bool> {
    if nonce.len() != NONCE_LEN || !nonce.iter().all(u8::is_ascii_hexdigit) {
        bail!("invalid nonce");
    }
    //parse hex
    let n = std::str::from_utf8(nonce)?;
    //get time and randomness
    if let (Ok(secs_nonce), Ok(random)) = (
        u32::from_str_radix(&n[..NONCE_TIME_LEN], 16),
        u64::from_str_radix(&n[NONCE_TIME_LEN..NONCE_HASH_OFFSET], 16),
    ) {
        //check time
        let now = unix_now();
        let secs_now = now.as_secs() as u32;

        if let Some(dur) = secs_now.checked_sub(secs_nonce) {
            //check hash
            let mut h = NONCESTARTHASH.clone();
            h.consume(secs_nonce.to_be_bytes());
            h.consume(random.to_be_bytes());
            let h = format!("{:x}", h.finalize());
            if h[..NONCE_HASH_LEN] == n[NONCE_HASH_OFFSET..] {
                return Ok(dur < DIGEST_AUTH_TIMEOUT);
            }
        }
    }
    bail!("invalid nonce");
}

pub(super) fn strip_prefix<'a>(search: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    let l = prefix.len();
    if search.len() < l {
        return None;
    }
    if &search[..l] == prefix {
        Some(&search[l..])
    } else {
        None
    }
}

pub(super) fn to_headermap(header: &[u8]) -> Result<HashMap<&[u8], &[u8]>, ()> {
    let mut sep = Vec::new();
    let mut assign = Vec::new();
    let mut i: usize = 0;
    let mut esc = false;
    for c in header {
        match (c, esc) {
            (b'=', false) => assign.push(i),
            (b',', false) => sep.push(i),
            (b'"', false) => esc = true,
            (b'"', true) => esc = false,
            _ => {}
        }
        i += 1;
    }
    sep.push(i);

    i = 0;
    let mut ret = HashMap::new();
    for (&k, &a) in sep.iter().zip(assign.iter()) {
        while header.get(i) == Some(&b' ') {
            i += 1;
        }
        if a <= i || k <= 1 + a || k > header.len() {
            //keys and values must contain one char
            return Err(());
        }
        let key = &header[i..a];
        let val = if header[1 + a] == b'"' && header[k - 1] == b'"' {
            //escaped
            if 2 + a > k - 1 {
                return Err(());
            }
            &header[2 + a..k - 1]
        } else {
            //not escaped
            &header[1 + a..k]
        };
        i = 1 + k;
        ret.insert(key, val);
    }
    Ok(ret)
}

pub(super) fn create_nonce() -> Result<String> {
    let secs = unix_now().as_secs() as u32;
    let mut random_bytes = [0u8; 8];
    random_bytes.copy_from_slice(&Uuid::new_v4().as_bytes()[..8]);
    let random = u64::from_be_bytes(random_bytes);
    let mut h = NONCESTARTHASH.clone();
    h.consume(secs.to_be_bytes());
    h.consume(random.to_be_bytes());

    let n = format!("{:08x}{:016x}{:032x}", secs, random, h.finalize());
    Ok(n[..NONCE_LEN].to_string())
}
