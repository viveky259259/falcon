//! `falcon-flutter`: the same program as `falcon`, under a name no other tool
//! ships. Another Dart linter (JacobDevelops/dart_falcon) also installs a
//! `falcon` binary with `check` and `lsp` commands, so whichever comes first on
//! `PATH` wins; this name is unambiguous. It compiles `main.rs` as is.

include!("main.rs");
