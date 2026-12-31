# A gallery for the tests

The files of a gallery like the one in `Sakuori/ymd-skins`, for `core/tests/characters.rs` and the unit tests of `karaoke/characters/`.

- `key.pub` is the public key of a pair made for this and thrown away: nobody can sign with it any more. To change a list, make another pair and sign all of them again.
- `older.json`, `first.json` and `newer.json` are the lists 6, 7 and 8, each one with its signature, as `gallery.json` has them. `senseless.json` is signed too, and says that a sheet has 4 GB. `stranger.json` is the list 7 signed with another key.
- The signatures are those of `minisign -S -t "gallery <number>"`: Ed25519 over the BLAKE2b-512 of `list`, and another one over that signature and its comment. They were made with the `crypto` of Node.
- `<id>.<version>.png` are the sheets: a single color, with the size of the one of Kiri, whose data the lists have with another name.
- `legacy.json` is the list 7 signed as minisign did before: over `list` itself, without the BLAKE2b. `legacy.pub` is the public key of its own pair, thrown away too.
- `skins.json` and `skins.pub` are a list that the tools of `Sakuori/ymd-skins` made, and the public key of another pair that was thrown away.
- `character.json` is those data alone, as `ymd-karaoke character` leaves them without the author and the license.
