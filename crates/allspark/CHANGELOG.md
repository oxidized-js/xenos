# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## v0.2.1 (2026-12-27)

### Bug Fixes

 - <csr-id-6df389e2eea0b25f3ef627f81f49fcaac3082d23/> Working out more kinks in Cargo Smart Release
 - <csr-id-e73344a4ede70c1b06dd9b97f967b3ca32302da5/> Working out kinks in Cargo Smart Release

### Commit Statistics

<csr-read-only-do-not-edit/>

 - 2 commits contributed to the release.
 - 2 commits were understood as [conventional](https://www.conventionalcommits.org).
 - 0 issues like '(#ID)' were seen in commit messages

### Commit Details

<csr-read-only-do-not-edit/>

<details><summary>view details</summary>

 * **Uncategorized**
    - Working out more kinks in Cargo Smart Release ([`6df389e`](https://github.com/oxidized-js/xenos/commit/6df389e2eea0b25f3ef627f81f49fcaac3082d23))
    - Working out kinks in Cargo Smart Release ([`e73344a`](https://github.com/oxidized-js/xenos/commit/e73344a4ede70c1b06dd9b97f967b3ca32302da5))
</details>

## v0.2.0 (2026-12-27)

### New Features

 - <csr-id-eeaeb695a4bd6735fc8a9ccbc78c97cc307a58aa/>
 - Removed remaining Hyper integrations and moved all logic to Mio.
- chore(xenos-client): Removed Hyper based http client.
- fix(allspark-macros): Fixed minor formatting issues.
- fix(xenos): Removed Criterion based benchmarks (they slowed down compilation significantly).
- test(xenos): Added more examples and tests.
- fix(xenos-macros): Fixed several logic bugs.
 - <csr-id-eeaeb695a4bd6735fc8a9ccbc78c97cc307a58aa/> Removed remaining Hyper integrations and moved all logic to Mio.
   chore(xenos-client): Removed Hyper based http client. 
   
   fix(allspark-macros): Fixed minor formatting issues.
   
   fix(xenos): Removed Criterion based benchmarks (they slowed down compilation significantly).
   
   test(xenos): Added more examples and tests.
   
   fix(xenos-macros): Fixed several logic bugs.

### Bug Fixes (BREAKING)

 - <csr-id-2fcc9b54939e8603a37d0b69a0f4c28406bf4f95/>
 - Restored multiple files after Git corrupted a checkout
 - <csr-id-2fcc9b54939e8603a37d0b69a0f4c28406bf4f95/> Restored multiple files after Git corrupted a checkout

### Commit Statistics

<csr-read-only-do-not-edit/>

 - 7 commits contributed to the release over the course of 13 calendar days.
 - 2 commits were understood as [conventional](https://www.conventionalcommits.org).
 - 2 unique issues were worked on: [#5](https://github.com/oxidized-js/xenos/issues/5), [#6](https://github.com/oxidized-js/xenos/issues/6)

### Commit Details

<csr-read-only-do-not-edit/>

<details><summary>view details</summary>

 * **[#5](https://github.com/oxidized-js/xenos/issues/5)**
    - Feat!(allspark): Created "allspark" runtime to replace Tokio. ([`5b628a4`](https://github.com/oxidized-js/xenos/commit/5b628a446c7eafade2e8c510826bc40c2e4962d0))
 * **[#6](https://github.com/oxidized-js/xenos/issues/6)**
    - Xenos-feature-custom-runtime ([`19c640b`](https://github.com/oxidized-js/xenos/commit/19c640b80c206c1f8594f9d22e2e715e8b4177bd))
 * **Uncategorized**
    - Release allspark_macros v0.1.1, allspark v0.2.0, xenos_macros v0.2.0, xenos v0.2.0, safety bump xenos v0.2.0 ([`35423b8`](https://github.com/oxidized-js/xenos/commit/35423b88ea25ac0bf0158cc66e149e6ca20d0671))
    - Feat!(allspark): Replaced Mio with libc::epoll ([`bada41b`](https://github.com/oxidized-js/xenos/commit/bada41ba7f80081ae54468e47565e1c75b3b491a))
    - Restored multiple files after Git corrupted a checkout ([`2fcc9b5`](https://github.com/oxidized-js/xenos/commit/2fcc9b54939e8603a37d0b69a0f4c28406bf4f95))
    - Removed remaining Hyper integrations and moved all logic to Mio. ([`eeaeb69`](https://github.com/oxidized-js/xenos/commit/eeaeb695a4bd6735fc8a9ccbc78c97cc307a58aa))
    - Fix!(xenos_node_addon): The TS server was hanging because Allspark’s task wakers only resumed tasks on the thread that created them. TypeScript route handlers resolve their promises on the JS thread, so the handler ran but the HTTP worker never resumed to send the response. ([`326a78d`](https://github.com/oxidized-js/xenos/commit/326a78db158450829908ab6c1f466c568eb8e8cf))
</details>

