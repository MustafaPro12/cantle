# auth

Password hashing, in-memory sessions and HS256 JSON Web Tokens for Cantle servers. Built on `std.crypto` and the `json` package, with no other dependencies.

```cantle
use auth

let stored = auth.hash_password("correct horse battery staple")
if auth.verify_password("correct horse battery staple", stored) {
    std.io.println("welcome back")
}
```

## Passwords

| Function | What it does |
| --- | --- |
| `hash_password(password)` | PBKDF2-HMAC-SHA256 with 60,000 iterations, a random 16-byte salt and a 32-byte key. Returns `pbkdf2-sha256$<iterations>$<salt_hex>$<hash_hex>`. |
| `hash_password_with(password, iterations)` | Same, with an explicit iteration count (at least 1). |
| `verify_password(password, stored)` | Constant-time check against a stored hash. Returns `false` for wrong passwords and malformed hashes. |
| `needs_rehash(stored)` | `true` when the stored hash uses fewer iterations than the current default (or is malformed), so you can upgrade it after a successful login. |
| `password_problems(password, min_len)` | Lists everything missing from a password (length, lowercase, uppercase, digit, symbol) so a sign-up form can show all problems at once. Empty list means OK. |
| `default_iterations()` | The iteration count used by `hash_password` (60,000). |

Upgrading on login:

```cantle
if auth.verify_password(input, user.password_hash) {
    if auth.needs_rehash(user.password_hash) {
        user.password_hash = auth.hash_password(input)
        users.save(user)
    }
}
```

## Sessions

`auth.SessionStore` keeps opaque 64-character random tokens in memory.

```cantle
var store = auth.SessionStore::new()
let token = store.create("ada", 24 * 60 * 60 * 1000)   // 24 hours; 0 or negative = never expires
store.verify(token)                                    // Some("ada") or None
store.get(token)                                       // Option<Session>
store.revoke(token)                                    // Bool
store.cleanup(std.time.now_ms())                       // drops expired sessions, returns count
store.count()
store.clear()
```

A `Session` has `user_name()`, `created_at()`, `expires_at()` (0 = never), `is_expired(now_ms)` and `remaining_ms(now_ms)` (-1 = never expires). `get` and `verify` treat expired tokens as missing. Sessions live in the server process only; restarting the server logs everyone out.

## JSON Web Tokens (HS256)

```cantle
let secret = "change-me"
let token = auth.jwt_sign(json.object([
    ("sub", json.of_string("user-1")),
    ("exp", json.of_int(auth.now_seconds() + 3600))
]), secret)

match auth.jwt_verify(token, secret) {
    Ok(claims) => {
        let sub = json.get_string(claims, "sub")
        std.io.println("user: {sub}")
    }
    Err(e) => std.io.println("rejected: {e}")
}
```

`jwt_sign(claims, secret)` writes the standard header `{"alg":"HS256","typ":"JWT"}`, encodes the payload compactly and appends an HMAC-SHA256 signature in unpadded base64url. `jwt_verify(token, secret)` checks the `HS256` algorithm, compares the signature in constant time, rejects tokens whose `exp` is in the past or whose `nbf` is in the future, and returns the claims as `json.Json`. `jwt_decode(token)` reads the payload without verifying it (debugging only).

## Notes and limits

- Tokens are signed, not encrypted: anyone holding a token can read its claims, so do not put secrets in them.
- Plain HTTP only. Run behind a TLS-terminating reverse proxy for HTTPS.
- Keep the JWT secret in an environment variable (`std.env.var("JWT_SECRET")`), not in source control.
- Test suite: 14 tests (`cantle test packages/auth/tests`), including the RFC 6070 PBKDF2 vector and the jwt.io reference token.
