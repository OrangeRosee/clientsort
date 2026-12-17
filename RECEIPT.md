# Package receipt: ClientSort 0.1.2

| field | value |
|---|---|
| version | `0.1.2` |
| file | `clientsort_hmod-0.1.2.hmod` |
| bytes | 97,164 |
| sha256 | `effc2a0a48a899be5ef8d5366b2e4f25b305a3fd69fc8bf760e5e3f89df96648` |
| source | tag `v0.1.2`: the tree there is the source that produced the archive |
| game | 26.3 |
| horizon | `8c402229c92778294e2a729623355f8427372a3c` |
| horizon-mixins | `e59da9094f0c2fdda6c627fe9eff22dec6a906f0` |

## Verification

- Built with `cargo horizon-mod build` against the SDK of the pinned Horizon build, on Windows 11, 2026-12-17. The mod uses only the SDK, so it ships no Cargo.lock.
- `cargo horizon-mod check` on this file passes: native-mod, native-1, portable.
- The unit tests of the game-independent modules `logic` and `policy` pass (11 tests, including 300 random inventories sorted through a click simulator).
- The source also type-checks against the prebuilt API of the 7ec3f5b Nightly.
- In game: built in the Horizon Launcher on the 7ec3f5b Nightly and tried in singleplayer by the author.
