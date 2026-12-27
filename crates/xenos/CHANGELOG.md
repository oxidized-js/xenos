# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## v0.2.0 (2026-12-27)

### Bug Fixes

 - <csr-id-b51d13f750719b0d668b39bba8b09f163803da12/> Updated README.md
   fix(allspark-macros): Updated README.md
   
   test(xenos): Updated/cleaned up examples

### Bug Fixes (BREAKING)

 - <csr-id-2fcc9b54939e8603a37d0b69a0f4c28406bf4f95/> Restored multiple files after Git corrupted a checkout

### Commit Statistics

<csr-read-only-do-not-edit/>

 - 8 commits contributed to the release over the course of 20 calendar days.
 - 21 days passed between releases.
 - 2 commits were understood as [conventional](https://www.conventionalcommits.org).
 - 4 unique issues were worked on: [#2](https://github.com/oxidized-js/xenos/issues/2), [#4](https://github.com/oxidized-js/xenos/issues/4), [#6](https://github.com/oxidized-js/xenos/issues/6), [#7](https://github.com/oxidized-js/xenos/issues/7)

### Commit Details

<csr-read-only-do-not-edit/>

<details><summary>view details</summary>

 * **[#2](https://github.com/oxidized-js/xenos/issues/2)**
    - Feature xenos client ([`d229297`](https://github.com/oxidized-js/xenos/commit/d2292972aa026d5a126c1fca3bedf892ab896285))
 * **[#4](https://github.com/oxidized-js/xenos/issues/4)**
    - Feat!(xenos): Added initial OpenApi integration using Utopia. ([`d53488c`](https://github.com/oxidized-js/xenos/commit/d53488c2c59717ed91276831778227edf1a7247e))
 * **[#6](https://github.com/oxidized-js/xenos/issues/6)**
    - Xenos-feature-custom-runtime ([`19c640b`](https://github.com/oxidized-js/xenos/commit/19c640b80c206c1f8594f9d22e2e715e8b4177bd))
 * **[#7](https://github.com/oxidized-js/xenos/issues/7)**
    - Feat!(xenos): Added Tower compatible middleware layer. ([`8fb78e0`](https://github.com/oxidized-js/xenos/commit/8fb78e0fc44bc387c7182efbf9139bf386d26c66))
 * **Uncategorized**
    - Updated README.md ([`b51d13f`](https://github.com/oxidized-js/xenos/commit/b51d13f750719b0d668b39bba8b09f163803da12))
    - Restored multiple files after Git corrupted a checkout ([`2fcc9b5`](https://github.com/oxidized-js/xenos/commit/2fcc9b54939e8603a37d0b69a0f4c28406bf4f95))
    - Feat!(xenos): Implemented Hyper compatible middleware layer. ([`6fb6204`](https://github.com/oxidized-js/xenos/commit/6fb62040350ef5ca058ae3dce084e0224108845b))
    - Fix!(xenos_node_addon): The TS server was hanging because Allspark’s task wakers only resumed tasks on the thread that created them. TypeScript route handlers resolve their promises on the JS thread, so the handler ran but the HTTP worker never resumed to send the response. ([`326a78d`](https://github.com/oxidized-js/xenos/commit/326a78db158450829908ab6c1f466c568eb8e8cf))
</details>

## v0.1.0 (2026-12-06)

### New Features

 - <csr-id-92faf37bf88e04966dfa6656ff41a5c2555f71e3/> Added GitHub workflows for NPM/Crates.io trusted publishing.
   feat!: Added xenos_client crate (built around Hyper Client).
   
   chore(xenos_macros): Added required metadata for initial Crates.io publishing.
   
   chore(xenos): Added required metadata for initial Crates.io publishing.
   
   docs(xenos): Added initial README file.
   
   docs(xenos_macros): Added initial README file.

### Bug Fixes

 - <csr-id-013ec29462ba90e65591f2753bd4b731f17ec6bd/> Added description to Cargo.toml
 - <csr-id-03851515c55e6d1f3e66642620dcf3e1f7cff1a4/> Added description to Cargo.toml

### Commit Statistics

<csr-read-only-do-not-edit/>

 - 4 commits contributed to the release.
 - 3 commits were understood as [conventional](https://www.conventionalcommits.org).
 - 1 unique issue was worked on: [#1](https://github.com/oxidized-js/xenos/issues/1)

### Commit Details

<csr-read-only-do-not-edit/>

<details><summary>view details</summary>

 * **[#1](https://github.com/oxidized-js/xenos/issues/1)**
    - Testing ([`4db9246`](https://github.com/oxidized-js/xenos/commit/4db92469ebdccc7cadcb5af8f8c85c1bb91ffaf2))
 * **Uncategorized**
    - Added description to Cargo.toml ([`013ec29`](https://github.com/oxidized-js/xenos/commit/013ec29462ba90e65591f2753bd4b731f17ec6bd))
    - Added description to Cargo.toml ([`0385151`](https://github.com/oxidized-js/xenos/commit/03851515c55e6d1f3e66642620dcf3e1f7cff1a4))
    - Added GitHub workflows for NPM/Crates.io trusted publishing. ([`92faf37`](https://github.com/oxidized-js/xenos/commit/92faf37bf88e04966dfa6656ff41a5c2555f71e3))
</details>

