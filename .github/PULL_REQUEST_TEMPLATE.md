## Summary

<!-- What does this change do, and why? -->

## Testing

<!-- How did you verify the change? Mention platforms tested (Windows, WSL, macOS, Linux). -->

## Checklist

- [ ] `cargo fmt --all`
- [ ] `cargo clippy --workspace --all-targets` passes without warnings
- [ ] `cargo test --workspace` passes
- [ ] New user-facing strings use Fluent (`fl!`) and are added to all locales under `crates/tenon/i18n/`
- [ ] If `Cargo.lock` changed, `scripts/third-party-licenses.py` was rerun
