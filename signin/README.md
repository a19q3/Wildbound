# Wildbound sign-in

Run this service separately from game servers. Use a dedicated PostgreSQL database with table creation rights and a trusted certificate for the sign-in origin. The native app accepts HTTPS only, with no path or trailing slash. The issuer comes from local configuration. A game server cannot select a new issuer for its clients.

```sh
npm ci
npm run build
export WILDBOUND_SIGNIN_ORIGIN=https://signin.example.org
export JOYID_NETWORK=testnet
export PGDATABASE=wildbound_signin
export TLS_CERT=/path/to/fullchain.pem
export TLS_KEY=/path/to/privatekey.pem
npm start
```

The server binds to 127.0.0.1 by default and uses the port in the origin. Use a local development certificate trusted by the browser and operating system, or a controlled TLS ingress. Configure the standard PostgreSQL environment variables for the service process only. Keep TLS keys, password files and database connection strings outside the checkout.

## Credential verification

The browser uses [JoyID CKB challenge signing](https://docs.joyid.dev/guide/ckb/sign-message). The server uses [SDK signature verification](https://docs.joyid.dev/guide/ckb/verify-message) from @joyid/ckb 1.1.4. The supported subset consists of WebAuthn ES256 primary and secondary keys. Reject session keys, unsupported algorithms and unverified bindings. Check the signed challenge, origin, relying party hash, user presence and verification. Decode the CKB address, compare the network and JoyID lock script, and retain the entire serialized script as the account identity.

For each sign-in, perform a separate current credential lookup using the network-specific JoyID credentials endpoint documented in the SDK's verifyCredential implementation. Require exact account and public key membership. Network errors, non-success responses or missing membership prevent admission. This trusts the JoyID registry. Actual provider responses for each key type and device recovery need end-to-end verification before release.

## Session handling

The desktop holds the verifier and listens on an ephemeral IPv4 loopback port. The browser delivers a single-use code and state to the fixed callback path. The exchange follows [PKCE S256](https://www.rfc-editor.org/rfc/rfc7636) and the [native loopback flow](https://www.rfc-editor.org/rfc/rfc8252). The optional naming grant is separate from the desktop session. Choosing a name can be deferred. Use Settings → Networking while signed in to bind a public name later. Reconnect to update the roster. A failed or conflicting name leaves the account playable.

The game server advertises a per-process UUID and a campaign identifier. Both are checked on ticket consumption. The issuer hashes codes, naming grants, sessions and tickets before storage. Session expiry is eight hours. Tickets expire after twenty seconds. A session can be revoked through POST /v1/revoke with its bearer token. The issuer checks revocation again when consuming a ticket. Admission never forwards a desktop session to the game server. Do not log request bodies, authorization headers, or callback URLs.

## Test boundary

Run the PostgreSQL tests against a disposable database whose name begins with wildbound_test. They use generated signing keys, the actual pinned signature verifier and a local membership fixture. The HTTPS service never installs a test registry. No external account, transaction or wallet balance is needed to run the tests. These tests do not establish successful sign-in on a real JoyID device.
