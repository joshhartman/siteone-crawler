# Scripts of the accessibility audit

- `axe.min.js` is axe-core 4.14.1 by Deque Systems, unmodified, under the Mozilla Public License 2.0.
  Source: https://github.com/dequelabs/axe-core/tree/v4.14.1, npm package `axe-core@4.14.1`,
  SHA-256 `29348999450cdf2849a8e70b7912fc2da85a849da39c0d0d5394f51d4a9ed95c`.
  Do not edit it: change its behavior with run options in `engine.rs` or on its results in `audit.js`.
  Its license texts are in `THIRD-PARTY-NOTICES.md` at the root of the repository.
- `axe-rules.json` is generated from the same package by `scripts/gen_axe_rules.mjs`.
- `audit.js` is part of SiteOne Crawler: it runs axe-core, adds the crawler's own checks and reduces
  the result to what the report needs.

To update axe-core: replace `axe.min.js`, run the generator, add guide entries for new rules
(`cargo test accessibility` names the missing ones) and update the version and hash here and in the notices.
