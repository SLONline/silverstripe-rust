# Security

`framework::security` ports members, groups, permissions and roles (`Member`, `Group`, `Permission`,
`PermissionRole`), the authenticators (`MemberAuthenticator`, remember-me tokens, basic auth), password
encryptors (bcrypt `blowfish`, PBKDF2, `php_hash`), lockout after failed logins, password expiry, `SecurityToken`
(CSRF), sudo mode and the inherited permissions of pages (`InheritedPermissions`). Password hashes and session
data are compatible with PHP, so the same users log in on both servers.

`silverstripe/login-forms` and `silverstripe/session-manager` are ported as their own crates.

Official counterpart: [Security](https://docs.silverstripe.org/en/6/developer_guides/security/).

Comparison scripts: `tools/login-flow.sh` (run it alone: PHP allows 10 logins per minute),
`tools/session-compare.sh`.
