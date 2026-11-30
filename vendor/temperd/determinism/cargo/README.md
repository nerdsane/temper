# cargo-determinism

Cargo frontend for the [determinism linter](../linter/README.md). It installs
and runs the nightly compiler driver while the frontend builds on stable.
The [determinism runtime](../../sdk/README.md) provides replacement APIs.

```sh
cargo install cargo-determinism
cargo determinism setup
cargo determinism check
cargo add temper-sdk # before accepting replacement suggestions
cargo determinism fix
```

### Randomness and automatic fixes

`cargo determinism fix` leaves `rand::random` calls unchanged. The linter offers
compatible SDK replacements for manual review because SDK randomness is not
cryptographic and seeded output is predictable. Do not accept these replacements
for secrets, tokens, or nonces. Keep security-sensitive randomness outside
deterministic code and record an intentional lint expectation where appropriate.
Unsupported output types receive guidance without a replacement suggestion.

Checks and fixes use the linter's pinned compiler, which may differ from the
project's usual toolchain. If compiler diagnostics identify unsupported language
features or editions, use a determinism release with a compatible pin or exclude
the affected package. Registry setup defaults to the exact frontend version;
`--version` remains an explicit override.
