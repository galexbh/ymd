# A gallery of stages for the tests

The stages of a gallery like the one in `Sakuori/ymd-skins`, for `core/tests/venues.rs` and the unit tests of `karaoke/venues/`. In the code they are venues.

- `key.pub` is the public key of a pair made for this and thrown away: nobody can sign with it any more. To change a list, make another pair and sign all of them again.
- `older.json`, `first.json` and `newer.json` are the lists 6, 7 and 8, each one with its signature, as `stages.json` has them. `senseless.json` is signed too, and says that a sheet has 4 GB. `stranger.json` is the list 7 signed with another key.
- `addresses.json` is a list that says where its files are, which no list of the gallery does.
- `characters.json` is a list of characters, without any, signed with the same key.
- The signatures are those of `minisign -S -t "stages <number>"`: Ed25519 over the BLAKE2b-512 of `list`, and another one over that signature and its comment. They were made with the `crypto` of Node.
- `<id>.<version>.png` are the sheets and `<id>.<version>-small.png` the small ones: a single color, with the measures that their pieces say.
- `stage.json` is the name and the pieces of one, as `ymd-karaoke stage` leaves them without the author and the license.
