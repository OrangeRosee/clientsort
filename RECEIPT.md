# Package receipt: ClientSort 0.1.1

| field | value |
|---|---|
| version | `0.1.1` |
| file | `clientsort-0.1.1.hmod` |
| bytes | 96,892 |
| sha256 | `c1691537178a4282515ed5ff015ac7be0980bc293b16c8e6337f7941a19144f2` |
| source | tag `v0.1.1`: the tree there is the source that produced the archive |
| game | 26.3 |
| horizon | `8c402229c92778294e2a729623355f8427372a3c` |
| horizon-mixins | `e59da9094f0c2fdda6c627fe9eff22dec6a906f0` |

## Verification

- Built with `cargo horizon-mod build` against the SDK of the pinned Horizon build, on Windows 11, 2026-12-17. The mod uses only the SDK, so it ships no Cargo.lock.
- `cargo horizon-mod check` on this file passes: native-mod, native-1, portable.
- The unit tests of the game-independent modules `logic` and `policy` pass (11 tests, including 300 random inventories sorted through a click simulator).
- The source also type-checks against the prebuilt API of the 7ec3f5b Nightly.
- In game: built in the Horizon Launcher on the 7ec3f5b Nightly and tried in singleplayer by the author.
