# Third-party software policy

Dadasco sp. z o.o. owns this process. The [Business Source License 1.1](../LICENSE) governs kubecmdr. Third-party components keep their own terms. Maintainers review intake and distributions, security responders triage advisories and Dadasco refers uncertain rights to counsel.

## Before adding a component

In the PR record the purpose, upstream source, pinned resolution and integrity evidence, license text, maintenance status, transitive changes and known advisories. Include vendored code, icons, fonts, tools and build scripts. Identify which targets ship the component. Review compatibility and notice, source or redistribution obligations before acceptance. Hold unknown or conflicting terms for review.

## Inventory each distribution

| Input   | Evidence to reconcile                                                                                                                                           |
| ------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| npm     | Compare package-lock.json and `npm ls --all` with shipped desktop and web bundles, separating development tools.                                                |
| Cargo   | Compare Cargo.lock and `cargo metadata --locked` with target features, linked Rust dependencies, native libraries and WASM.                                     |
| Desktop | Inspect macOS app and DMG contents and Windows portable and installer payloads, including bundled runtimes and assets.                                          |
| Server  | Identify the final image by digest. Inventory base OS packages, linked libraries, server executable and embedded browser assets. Track build stages separately. |

For each artifact produce a software bill of materials with versions, provenance, licenses and hashes. Reconcile it against the actual payload. Package required copyright notices, licenses, attributions and any required source or offers with the distribution. Archive the reviewed inventory, notices and sign-off beside release evidence. Block distribution when obligations remain unresolved.

## Run and interpret the checks

Run `npm ci --ignore-scripts --no-audit`, `cargo fetch --locked`, `cargo fetch --locked --manifest-path experiments/gpui-pods/Cargo.toml` and `node scripts/supply.mjs` from the repository root. The private laptop job uses the protected [dependency selector](../.github/workflows/dependencies.yml) for signed maintainer PRs. External PRs get a full scan in a disposable VM. It verifies the trusted checkout against the PR base commit before using its scanner, HTTPS probe and policy. Missing inputs or a failed comparison block the job. Never use a candidate policy to authorize that candidate.

The signed job compares the head with its merge base. A merge requires current main and an identical merge tree. The check covers the entire diff, including deletions and both sides of renames. It scans changes to npm and Cargo manifests, lockfiles, registry settings, Rust toolchains and build scripts, Docker and bundler configuration, workflow dependencies, scanner code, policy files and vendored inputs. Keep the workflow patterns current when adding a dependency source. Ordinary application code, tests and documentation alone skip the hosted build, scan and report upload. A successful comparison alone provides no release evidence.

Maintainers can inspect the signed job’s private `changes.md` report on the Mac. The report lists the compared commits, matching input categories, changed paths, line counts and links to the PR diffs. The check is file-based. Any edit to a listed input triggers a scan, even if it leaves versions unchanged. For example, changing a workflow can change the actions or tools it runs. The report shows up to 500 paths with matches first and previews up to eight recognized lines per file for the first 30 inputs. Follow the links for the full diff. The limits only apply to the display.

The Mac watcher scans protected main daily while awake. Check the dated local report and catch up manually after downtime. Versioned builds always scan the tagged revision. Each full run builds one hosted image, scans it and tests HTTPS on the same image in an isolated Docker network. Inspect the private report or the successful versioned build’s dependency-review artifact. A failed hosted tag scan withholds the output directory. Desktop distribution scans remain mandatory for each package.

The checker inventories all locked npm and registry Cargo packages, including build tools and platform variants. This conservative list covers bundled JavaScript and WASM inputs. It does not prove which inputs survived bundling. Compare the lockfile changes with build inputs and review assets, native libraries and installer payloads manually. Record excluded components and the reason in release evidence. Inspect any newly copied or modified upstream files and add them to `vendored` with versioned package URL `id`, repository-relative file `path`, SHA-256 hex `digest` and `changes` describing modifications or unchanged status.

For static assets derived from a locked npm runtime package, the scanner checks each declared file against its digest and reuses the package’s inventory evidence. Keep the source in the lockfile while using this method. A missing runtime source, an unverified package or a file outside the repository fails the check. Recording a file grants no new license approval.

### Record a license decision

The first review on 2026-12-13 covered 17 expressions for 64 locked packages at revision `1e9b975`. The second review on 2026-12-13 added 599 packages across 14 more expressions at revision `1b8bace`. The third review at `fd51adf` added 71 packages, including 38 for development only. The fourth review at `afb08d4` added 11 Cargo packages, including five MPL-2.0 crates. Include the verified source archives and instructions with each distribution as described in the [release guide](releasing.md). The fifth review at `586c6db` selected MIT for `cesu8` 1.1.0 and limited `stackback` 0.0.2 to development use. The sixth review at `e9fb220` approved three Rust subcrates and two Debian timezone packages under the additional checks below. The seventh review at `cf5f494` required both MIT and Apache-2.0 obligations for five Cargo versions. The eighth review at `3b9c7e0` added the two embedded-code decisions below. The ninth review at `8b56ed8` added three Debian packages with source requirements. The tenth review at `8221ce8` added eleven restricted Cargo records and excluded media-types. Together these decisions cover 773 components per hosted inventory across 42 expressions. There are 774 records because base-files has two architecture-specific approvals. The eleventh review on 2026-12-14 approved the MIT terms for `@xterm/xterm` 6.0.0 and `@xterm/addon-fit` 0.11.0 at revision `0179514`. These two runtime records bring the policy total to 776. Retain both packages’ copyright and permission notices in the shipped application. Keep the 39 development-only restrictions in place. Other packages remain blocked even if they declare the same terms. Dadasco owns subsequent decisions. Keep the assessment private and include the approved scope in a signed policy PR.

1. Record the reviewer in `reviewedBy`, the UTC decision date in `reviewedOn` and the assessed commit in `reviewedRevision`. Preserve the decision history in Git. Add each approved expression verbatim to `allowed`.
2. Under `approvals` use the exact versioned package URL as key. Record the full declared `license`, the approved `selected` terms and the npm integrity string or Cargo checksum as `integrity`. A changed version, checksum or declaration requires fresh approval. Only the reviewed Debian records below may use an image-bound hash instead of a lockfile integrity value.
3. Choose only an explicitly offered alternative. Preserve all AND obligations and WITH exceptions. For `(MIT OR Apache-2.0) AND Unicode-3.0`, the first review selected `MIT AND Unicode-3.0`. A slash does not establish a choice. For a Cargo declaration of `MIT/Apache-2.0`, `Apache-2.0/MIT` or `Unlicense/MIT`, verify the grant inside the checksum-matched archive before proposing MIT. Record its location in `choiceSource` as `README.md` or `src/lib.rs`. The checker validates the recorded path value. The reviewer must read the terms and confirm the choice. Other slash forms remain blocked. Approval of an alternative does not approve any other package under that license.
4. For npm approvals limited to build and test use, set `scope` to `npm-dev`. Every matching lockfile entry must have `dev: true`. The checker rejects other npm scope values and rejects a development-only package identified in a scanned artifact. The [GPUI browser build](../experiments/gpui-pods/bundle.mjs) accepts static imports only from the first-party module list. It rejects package imports, nested installs and dynamic imports other than the generated WebAssembly binding. Desktop builds use Cargo directly. Review the actual build graph and delivered assets independently, since the lockfile alone cannot show what reached a bundle.
5. Verify the notices actually delivered with each artifact. The checker includes nested license and notice files below installed package roots with their relative paths. Nested terms cannot replace root evidence. Inspect embedded source headers, omitted platform packages, SDKs and generated assets separately. License decisions do not waive attribution, distribution or advisory checks.

### FluxCD graph intake

The [original proposal](../policy/flux-graph-intake/proposal.json) records the 21 additional packages reviewed for the former layout worker in PR #23. For builds of that client, recover the matching lockfile, supplemental credits and ELK source references from the shipped revision. The last pre-removal revision on this branch was `e8835af`. The current supply tests reject the retired graph packages and stale npm credits.

### GPUI preview intake

Inventory both Cargo locks. A shared package version must have the same archive checksum in both. The [hosted image](guides/hosted.md#test-the-standalone-gpui-image) now requires the `gpui-pods` package’s full-feature `kubecmdr-gpui` binary for WebAssembly. Check the compiler evidence against the separate GPUI lock and compare the emitted module byte for byte with the embedded asset. Review the browser graph and both Linux server graphs before updating runtime pins. Keep the existing desktop packaging restrictions in force. The pinned dependency workflow fetches the root workspace. The trusted scanner fetches the matching browser lock. Review the workflow pair separately for change detection on `scripts/build-gpui.mjs`, `experiments/gpui-pods/bundle.mjs` and the browser bridge. An incomplete offline cache must block release.

Removing the webview UI retired 55 npm approvals, 35 supplemental attribution entries and four notice files used only by retired packages. The [artwork source](../policy/lucide-source.json) retains the existing archive integrity, static asset digests and Lucide and Feather license text reference. The scanner verifies both vendored files independently of npm installation. The remaining npm packages are build and test tools. The earlier FluxCD layout review describes a retired dependency graph.

The [browser font record](../policy/gpui-font.json) pins the cosmic-text archive, the original Inter and Fira Mono fonts, their SIL Open Font License texts and the modified Connections Sans face. The scanner checks these bytes against the Cargo cache and the checkout. The [generator](../experiments/gpui-pods/fonts/semibold.py) reproduces the subset with FontTools 4.61.1. Review the font terms separately from the Rust package license. This inventory entry grants no distribution approval.

On 20 December 2026 the maintainer approved the [standard GPUI entries](../policy/gpui-intake/dependencies.json) for the separate [preview lockfile](../experiments/gpui-pods/Cargo.lock) at revision `d60db03`. A follow-up at `6561449` verified the Rust standard library sources cited by `core_maths` and `crossbeam-epoch`. Preserve the [Rust MIT text](../policy/notices/rust-MIT-23f18e03dc49.txt) and contributor credit alongside both crates’ notices. At `3e0e98d` the review verified seven more MIT selections with inherited credits. When the original source revision was unspecified, the catalog identifies the version used for comparison.

The review at `156e2c8` confirmed the original author credit and MIT grant in `aes`. It also verified that the only image in the `tiff` archive matches its synthetic test pattern. The third-party benchmark images were excluded. Keep the fixture credits with the original notice.

The review at `71589de` verified the MIT texts and contributor credits for the signal handling and nonblocking I/O code in `calloop`. The catalog records the cited `async-io` revision and the comparison releases for the two unversioned signal sources.

At `bc5146e` the maintainer selected MIT for 14 more exact versions with verified author or project credits. Preserve the upstream Paste credit for both Pastey versions and the REUSE copyright statements for `half`. For packages with no listed authors the catalog identifies the project from the manifest.

The review at `53c27b8` confirmed the project or author credits for `weezl` and `codespan-reporting`. Keep the [mime notice](../policy/notices/mime-MIT-8b87502eddb2.txt) with `data-url` and the Serde MIT text and project credit with `smol_str`. The catalog identifies both upstream source revisions.

The review at `cd418cd` confirmed `cosmic-text` font sources and notices in the local and hosted browser builds. Preserve the font notices and the renamed subset record. For `image-webp`, both cited libwebp revisions supply the same COPYING and PATENTS texts. Keep those texts with the NeuQuant notice for `color_quant` and the SIMD module credit and AUTHORS list for `sha1_smol`.

The review at `1e3036f` selected MIT for `macro_rules_attribute` and its proc macro, BSD-3-Clause for `moxcms` and `pxfm`, and Apache-2.0 for `self_cell` and `imgref`. These six choices apply only to the versions in the preview policy. Preserve the full declarations and all archived license files.

The review at `d892d03` retained both MIT and Apache-2.0 for `console_error_panic_hook`, `qoi`, `quick-error` and `rangemap`. Both license hashes are mandatory for each package. Preserve the separate [QOI reference implementation credit](../policy/notices/qoi-reference-MIT-bda7f252e405.txt) from the four bundled C files.

The review at `5f3d4cc` confirmed explicit MIT alternatives for `bitstream-io`, `etagere`, `flume`, `num-bigint-dig`, `rustc-demangle`, `rustc-hash` 1.1.0 and `wio`. Each record pins the file containing the grant. Keep the Rust credits and the Go license and patent files for the referenced code and tests. The `wio` archive disables two modules compared with the cited revision. Its grant headers and license files match.

The review at `cc212af` confirmed Apache-2.0 for the GPUI Windows platform, D3D11 renderer and WebGPU renderer. Preserve the MIT grants for Eric Lengyel’s Slug shader and Microsoft Terminal alongside the Slug notice. The Windows destination list also references windows-rs, Windows classic samples and VS Code. Keep all three source credits.

The review at `91567b9` confirmed the AccessKit core, consumer and Windows adapter grants from the corresponding upstream revisions. Preserve the author list, Chromium license and source headers together with the kurbo credit for geometry. The macOS adapter includes additional material from objc2 and remains under review.

The review at `7916c9d` confirmed the credits for `inventory`, `pin-project-internal`, `rustc-hash` 2.1.5, `roxmltree` and `naga`. Preserve the inherited Ghost, assert-impl, async-trait, ego-tree and hexf notices. The catalog labels reference revisions used for comparison when a source cited only a project.

The review at `8193a93` checked the explicit MIT alternatives in `unicode-properties` and `unicode-vo`, including the Unicode 16 version and every mapped vertical orientation against revision 17. Both HarfRust versions retain the Unicode data notice and HarfBuzz 13.0.0 credits. The 0.5.2 MIT text comes from its source revision and matches the 0.12.0 archive.

The `vte` 0.15.0 decision at `66c1f96` covers the default and standard library features seen on all three targets. Keep the Alacritty credit and Apache text for `src/ansi.rs`. The graph check flags any other feature set for review.

The `cbindgen` 0.28.0 review at `f8f7e07` covers a macOS build tool. Both generated `scene.h` copies matched. All 38 named types trace to GPUI inputs and the header contains no function bodies. The private source archive matches the lock. Source delivery and Apple distribution remain separate checks.

Both `fontdb` versions reviewed at `60eb014` credit the Servo font matcher and keep the Tuffy fixture grant. No complete Tuffy file appeared in the inspected macOS or browser builds. Version 0.24.0 also includes a subset of `ttf-parser` 0.25.1 and binary search adapted from Rust.

The `unicode-linebreak` 0.1.5 archive reviewed at `43555e8` matches upstream revision `829adeed3c07ed160c1c721b61806eb902a4c1f0`. Its locked generator reproduced `src/tables.rs` byte for byte from the official Unicode 15 `LineBreak.txt`. Keep the Unicode notice with the Apache text.

The `ttf-parser` 0.25.1 review at `f38c455` preserves rustybuzz, HarfBuzz, Rust, num-traits and FontTools credits, plus the COLRv1 test font license. The library source does not include the example and test fonts. No complete fixture matched the inspected macOS or browser builds.

The locale and font configuration review at `01bc7af` traced the Android property lookup to AndroidRuntime.cpp and compared the browser bindings with the `js-sys` archive in the locale package lock. The FarsiWeb permission and publicity conditions accompany the Persian configuration fixture. It is outside the three active graphs.

The `swash` and `gimli` review at `8e3e2e8` checked all 42 Arabic joining transitions, the ICU4X line classes and 1,488 non-ASCII case mappings against Unicode 17 with the two DWARF overrides. Preserve the Unicode 13 and 17 data notices, Rust and rust-dwarf credits, HarfBuzz and ICU4X terms, and the LLVM grant for the test-only fixture.

The `wgpu` 31.0.1 review at `c4d21d3` matched all 129 generated WebGPU modules against `web-sys` 0.3.104 after excluding conditional compilation attributes, comments and whitespace. Preserve the binding license. Documentation diagrams are referenced by the documentation build and did not match complete assets in the inspected binaries.

The lockfile review at `cd540d6` compared `allocator-api2` source with the Rust 1.63 core, alloc and standard libraries. All 863 instruction names and opcodes in `spirv` matched the Khronos grammar for Vulkan SDK 1.4.341.0. Preserve the grammar credits and the Apache text from the rspirv revision. Neither crate appears in the three active graphs.

The `glow` review at `bdd7792` confirmed the browser target selects the Web API module. Its separate native GL module names `phosphorus` 0.0.22. All 709 loaded command names and 1,515 constants matched the Khronos registry comparison. Both upstream credits accompany the package notices.

The `tiny-skia` 0.12.0 review at `a7a9c77` confirmed the original Skia BSD terms and the Rust port credit. The six modified vector modules credit `wide` under Zlib. All 121 PNG files were test inputs and none matched a complete file in the inspected builds.

The maintainer approved `float-ord` 0.3.2 separately at `f01f0a0`. Its README explicitly offers MIT. The checks pin the complete grant file and the archive digest while preserving the original `MIT / Apache-2.0` declaration. This decision covers no other version or package.

The `image` 0.25.10 review at `3caf4e2` matched the JPEG transform terms and twelve constants to libjpeg 9a. Keep the original IJG README, identify the Rust translation and include the acknowledgment in any accompanying executable documentation. The catalog also retains the doc-comment and Rust credits.

The `zune-jpeg` review at `181c448` confirmed the external JPEG fixtures are test references outside the archive. Keep the stb_image grant, libjpeg-turbo license and IJG README with the decoder credits and the Arm Neon and Huffman source headers.

The `lyon_geom` 1.0.20 review at `9bde6e5` matched the Paper.js and kurbo ports to their cited revisions. Keep the Paper.js notice and both historical kurbo texts with the Lyon MIT grant. The Numerical Recipes citation identifies the quadratic root equations.

The `gpui-macros` 0.3.0 review at `6f80a87` traced the property test documentation to Zed pull request 50935. Its lock pins proptest at `3dca198`. The GPUI example adapts the custom strategy syntax. Retain the distinct 2016 subcrate and 2026 repository MIT notices alongside GPUI’s Apache-2.0 terms.

The `kurbo` 0.13.2 review at `030a2c9` reproduced all 165 quadrature entries and checked the curve attribution, Lyon arc and fontTools ports. Keep the Apache-2.0 text for Google’s cu2qu code in addition to the MIT choice. Retain the Vello and Skia notices for the stroke example and tests.

The `heapless` 0.9.4 review at `cde22c2` confirmed the [queue reference](https://web.archive.org/web/20250117082625/https://www.codeproject.com/Articles/43510/Lock-Free-Single-Producer-Single-Consumer-Circular) includes a public domain dedication. Keep the Rust and anyhow MIT texts. The adapted conduct document separately credits the Node.js policy under CC BY 3.0 and Contributor Covenant 1.3.0 under its [historical CC BY 4.0 grant](https://github.com/EthicalSource/contributor_covenant/blob/519ee05a2a6c888129d5318db60893a8238f5c96/LICENSE.md).

The `resvg` 0.49.0 review at `8d7bd13` confirmed the [Getreuer grant](https://web.archive.org/web/20150808015907id_/http://www.getreuer.info:80/home/gaussianiir) for the two-dimensional filter. Keep the simplified BSD terms from his IPOL implementation, the fastblur MIT text and the [Ferris](https://rustacean.net/) CC0 dedication. The rounding reference supplies the numeric identity used in the Rust code.

The `pathfinder_geometry` 0.5.1 review at `4aaee0a` confirmed the explicit MIT option in all nine archived Rust modules. The recorded upstream revision was unavailable. The original manifest and all nine modules matched `servo/pathfinder` at `1cd5966`, which supplies both license texts. The matrix code uses column operations in Rust and cites the SSE discussion.

The `gpui_platform_linux` 0.3.0 review at `7ae3cd5` confirmed the winit 0.29.11 monitor and hint sources, Arboard clipboard grant and GTK double-click defaults. The Chromium cursor revision `d3069cf` also contains the X11 edge mapping. The separately cited X11 revision was unavailable. Preserve all three code notices. This entry is outside the three active graphs.

The `xcb` 1.7.1 review at `51351a4` matched the original manifest and source files to tag `v1.7.1`. The tag’s 31 upstream protocol files match [xcb-proto 1.14](https://xcb.freedesktop.org/dist/xcb-proto-1.14.tar.gz). The generator uses modified XML files with the same license headers. Keep the protocol COPYING text, the schema and XML headers and the four Rust file notices with generated bindings.

The `v_frame` 0.3.9 review at `dd633f3` matched the source and BSD-2-Clause license to the recorded revision. The headers also reference the [Alliance for Open Media Patent License 1.0](https://aomedia.org/license/patent-license/). Preserve that text with the credits. The scope is `lockfile-only`. Any build or runtime use requires a separate review of the implementation, patent availability, notice and termination conditions.

The `av1-grain` 0.2.5 review at `3568f4c` confirmed the source headers and the adaptation of `photon_noise_table.c`. Retain the AOM BSD text and 2021 credit with the rav1e notices and the complete patent license. The same `lockfile-only` restriction applies.

The `av-scenechange` 0.14.1 review at `8ed0d49` confirmed the MIT package license and separate terms in 27 assembly files. Retain the dav1d BSD notices, the x264 macro permission and author list, the rav1e and AOM BSD texts and the AOM patent terms. This decision covers lockfile inventory only.

The `rav1e` 0.8.1 review at `0694966` confirmed the BSD-2-Clause archive and inventoried 212 source headers. Retain the dav1d and x264 permissions, the original patent file and the AOM reference text. The archive uses typographic quotes and spells one word differently in the disclaimer. This record covers only the lockfile. Enabling the encoder requires separate review.

The `mac-notification-sys` 0.6.16 review at `e01b068` matched the Rust and Objective-C sources and README to upstream revision `84e2028`. The archived README explicitly offers MIT. Retain the package authors and both upstream license texts for lockfile inventory only. The wrapper imports system headers at build time. Any active use requires separate SDK review.

The `zlib-rs` 0.6.10 review at `f8673e7` confirmed the Zlib declaration at `ead6f42`. The [publisher’s PDF](https://journals.plos.org/ploscompbiol/article/file?id=10.1371/journal.pcbi.1003419&type=printable) matches the 102,400-byte test fragment starting at offset 92,160. Retain the CC BY 4.0 attribution and identify the excerpt. The supplemental notices also cover the zlib and zlib-ng ports, Agner Fog’s vector library, `simd-adler32` and Tokio’s `ReadBuf`. This package is absent from the three active graphs.

The maintainer approved MIT for SeaHash 4.1.0 at `cc147bd` for GPUI intake. Both manifests declare MIT. The original source files match Redox revision `94b632a` and Debian’s upstream archive matches the Cargo checksum. Retain the [upstream credits and MIT text](../policy/notices/seahash-mit-8f71071a05d4.txt) from Debian’s copyright file. The packaging-specific credits are outside the Rust archive.

For `svg_fmt` 0.4.5 the maintainer approved a single GPUI exception at `2245302`. Its slash declaration has no explicit alternative in the archive. All original files match the `svg_fmt` directory at `nical/rust_debug` revision `93f414c`. Use the [repository MIT grant](../policy/notices/svg-fmt-mit-7e98bed7f100.txt) for this archive alone. Verify the pinned archive, original manifest, revision, repository path and license text before using this record. Other slash declarations still require their own evidence.

The GPUI 0.3.0 decision at `398d2d1` covers Apache-2.0 library builds and the required build script only. Retain the Microsoft Terminal notice for `src/platform.rs`. The two references to `black-cat-typing.gif` are in `examples/gif_viewer.rs` and `examples/opacity.rs`. All examples, test fonts and test fixtures remain excluded. The library scope does not authorize distribution.

The `read-fonts` 0.41.0 review at `f6bff90` covers the MIT library with `experimental_font_api,std`. Keep the [Adobe glyph list terms](../policy/notices/adobe-glyph-list-c85f2b0da9de.txt) and FontTools notice. The archived AAT, feat, ltag and trak examples occur in `#[cfg(test)]` modules. The scope excludes those modules, embedded font samples and other test fixtures. Distribution remains blocked.

The browser uses `read-fonts` 0.37.0 under the MIT library scope reviewed at `fb14835`. Its license credits Colin Rothfels. Preserve the FontTools notice. This version has no Adobe glyph list. Only the `libm,std` library is covered and the manual examples and all other tests remain excluded.

The `read-fonts` 0.47.0 browser review at `cf1509d` confirmed the MIT library with only `std` enabled. The Adobe glyph list and Zapf Dingbats data carry identical notices. Preserve that text and the FontTools notice. Test fixtures and distribution remain excluded.

The `nom` 8.0.0 review at `3cc7af4` confirmed Geoffroy Couprie’s MIT license for the package record only. The floating-point example credits Valentin Lorentz’s GPL-3.0-or-later parser. The preview keeps this version under `gpui-inventory` and blocks its activation. Resolve the adapted example before any use.

The `winnow` 0.7.15 review at `ef2dd07` confirmed the MIT library in the Apple Silicon build trace with `alloc,default,std`. Its `_topic` module requires `unstable-doc`. Keep that feature, documentation, tests and the parser example outside the scope. Retain the original `nom` credit.

The `zbus` 6.7.0 and `zgvariant` 2.0.0 inventory review at `70cedfc` confirmed the workspace MIT texts and matching Rust sources. Both variant implementations reference GLib `gvariant.c` at `e1d47f0`. Keep the copied comments and their LGPL-2.1-or-later terms under review. Neither package is approved for active use.

At `efb6621` the `smol` 2.0.2 and `tauri-winrt-notification` 0.8.1 original files matched their upstream sources and images. Cargo marks the latter checkout dirty, so the review compared every original file to `ccac7a5`. Record the MIT package grants for inventory only. The smol logo, Tauri marks and JPEG fixtures remain outside clearance.

The `sysinfo` 0.31.4 and `ntapi` 0.4.3 inventory review at `184e6d1` confirmed the original files and MIT declarations. The SMC adaptations, Windows comment and phnt header history still require review. Keep both versions out of active builds.

The gl-rs inventory review at `7223e62` confirmed Apache-2.0 for `gl_generator` 0.14.0 and `khronos_api` 3.1.0. All 66 registry inputs matched the four upstream submodules. Retain the ANGLE and Khronos notices. The Windows header references and historical WebGL extension terms still block activation.

The `freetype-sys` 0.20.1 review at `17de188` confirmed the MIT wrapper and the separate engine license choices at `59b294d`. Neither engine license has been selected. Keep the wrapper and all bundled sources restricted to inventory.

At `a1371a0` the maintainer approved `dwrote` 0.11.5 under MPL-2.0 for inventory only. All original files matched `5bbe910` and the privately staged MPL source matched the lock. This does not extend the `cbindgen` build-tool decision. Any use or distribution requires a separate source delivery review.

The `khronos-egl` 6.0.0 decision at `45a1da9` uses Apache-2.0 for inventory only. The archived README explicitly offers that choice. The checksum-matched `egl` 0.2.7 manifest also declares Apache-2.0. The fork’s statement about relicensing inherited code remains outside this decision.

The `libfuzzer-sys` 0.4.13 inventory review at `a1b017e` confirmed the crate’s NCSA statement alongside `Apache-2.0 WITH LLVM-exception` in 55 source files. Retain the MIT wrapper license, the NCSA terms, the LLVM exceptions and compiler-rt credits. The conflicting notices remain unresolved and this version cannot be activated.

The 277 exact package versions include 226 MIT, 25 Apache-2.0, 9 BSD-3-Clause, four Unicode-3.0, 4 BSD-2-Clause and 2 Zlib selections. One build tool and one inactive archive use MPL-2.0. Four further records require both MIT and Apache-2.0. One inventory record preserves MIT AND NCSA and the LLVM exception. For standard declarations the review chose MIT when explicitly offered and otherwise retained the sole declared license. Recheck the version, archive checksum and declaration on each change.

Keep the [preview credits and supplemental notices](../policy/gpui-intake/attributions.json) with their original sources. Run `node --test scripts/gpui-intake.test.mjs` to check the records against the lock and the document hashes. Run the [offline notice check](../experiments/gpui-pods/README.md#inspect-preview-notices) and review the actual archive contents, generated notices and delivered assets independently. Keep the assessment private.

The [GPUI SDK holds](../policy/gpui-intake/sdk-holds.json) record declarations and credits separately from approvals. At `5dfd0b5` the maintainer authorized this limited record for 13 Objective-C binding archives. Nine declare MIT. Four declare Zlib OR Apache-2.0 OR MIT. Preserve the upstream SDK caveat, license texts and project credits without selecting terms. The diagnostic checks the locked bytes, manifest, source revision and path. These entries alone grant no clearance for compilation, use or distribution. See the [internal macOS scope](#internal-macos-development) for the separate development decision.

At `8a79bbd` the maintainer extended the declaration-only record to four macOS dependencies. Retain the MIT option and other declarations for `accesskit_macos` 0.26.3 and `mach2` 0.6.0, and the Apache-2.0 declarations for `gpui_platform_apple` and `gpui_platform_macos` 0.3.0. Preserve the AccessKit authors, Chromium notices, Mach credits, Zed credits and Slug shader attribution. Review the SDK and embedded code separately, including the Ghostty adaptation. These four holds do not select a license or authorize use.

These decisions apply only to GPUI intake. They leave the application policy, Apple holds, compiler restrictions and release gates unchanged. Keep packages with separate embedded terms or unresolved provenance under review. A distribution still requires a trusted scan of the preview lock and the actual payload.

### Internal macOS development

On 20 December 2026 the maintainer authorized a [separate GPUI scope](../policy/gpui-intake/macos-development.json) for development and testing on controlled Apple Silicon Macs under the applicable agreement. The initial review covers the MIT option for 16 held bindings and three restricted bindings at `fedbd2c`. Keep the original [SDK caveat](../policy/notices/LICENSE.md-7f976f7e9cb2.txt) and all inherited notices. Review the applicable [Xcode and Apple SDKs Agreement](https://www.apple.com/legal/sla/docs/xcode.pdf), including sections 2.2, 2.4 and 2.7, separately for any other use.

The internal check pins the SHA-256 of each combined notice and credit block after trimming trailing whitespace. An omitted or changed supplemental credit requires another review. Only the listed library units and required build scripts with the exact archived versions and features qualify. This decision covers neither third-party tests and examples nor source redistribution, packaging or release. The [internal check](../experiments/gpui-pods/README.md#check-a-native-desktop-build) preserves the distribution findings and rejects any missing or changed unit. Application approvals, inventory scopes and Apple holds remain unchanged.

For `mach2` 0.6.0 the internal review selected MIT. The original manifest, Rust sources and license texts match revision `74fabb1`. Its README offers MIT explicitly. Keep the Nick Fitzgerald and Yuki Okushi credits and all three texts. The Mach declarations, including two external functions attributed to `mach/mach.h`, remain subject to the SDK restrictions outside this scope.

For `accesskit_macos` 0.26.3 all nine archived Rust source files match AccessKit revision `c88605b` and offer the MIT option selected for internal development. Keep the upstream authors and both license texts. Preserve the 2018 Chromium credit in `src/node.rs` alongside the separate 2015 [Chromium license](../policy/notices/AccessKit-LICENSE.chromium-845022e0c1db.txt) from that revision.

For `gpui_platform_apple` 0.3.0 the Apache-2.0 internal decision includes the build script and library with `default,font-kit,runtime_shaders`. The archived Rust and Metal sources match GPUI revision `531fd5d`. Preserve the [2012 Chromium terms](../policy/notices/chromium-thread-f77133324f35.txt) for the audio priority reference and the Slug [MIT terms](../policy/notices/Slug-MIT-8b284b866415.txt) and [notice](../policy/notices/Slug-NOTICE-37d1aff22dfd.txt). The generated Metal source in the executable matched the scene header, newline and archived shader. The font tests in `src/text_system.rs` are excluded.

For `gpui_platform_macos` 0.3.0 the Apache-2.0 internal decision covers the library with `font-kit,runtime_shaders`. The archive matches GPUI revision `531fd5d`. Preserve the Chromium screen reference at 66.0.3359.158 with both its 2012 source credit and 2015 license. Keep the [Ghostty terms](../policy/notices/ghostty-MIT-386211873e5b.txt) from the cited pull request and the [keyboard inspector terms](../policy/notices/keyboard-inspector-MIT-691756526c86.txt) for the mapping generator. The display-link MIT text matches the existing [MIT document](../policy/notices/dispatch2-MIT-30fefc3a7d6a.txt). Keep its own authors and source in the record. The unversioned references use comparison revisions `3278013` for display-link and `d812893` for keyboard-inspector.

### Direct Apple Silicon DMG

On 21 December 2026 Dadasco confirmed its review of the applicable Apple terms for the [23 exact compiled GPUI dependencies](../policy/gpui-intake/macos-dmg.json) assessed at `cac59c4`. This decision covers the direct download of the Apple Silicon application in a DMG only. It includes 21 MIT decisions and two Apache-2.0 decisions. Retain the supplemental terms and credits. The [comparison](../scripts/gpui-macos-distribution.mjs) requires matching compiler units, features, notice hashes, registry checksums and runtime occurrences. A change to internal development approval cannot extend distribution rights.

The same review permits 56 additional names and versions in the cargo-auditable metadata of `/Contents/MacOS/kubecmdr-desktop` only. Retain every occurrence in the SBOM. The identifier record selects no license and grants no code or source rights. Reject a changed list, any other location, an archive change or a matching normal, build, proc macro or compiler unit. These limits include the older Apple binding names, IO Surface, the four media packages and `nom`.

For the same direct DMG, the 125 GPUI intake decisions are conditional on the verified archives, notice text, enabled features and source obligations. The 104 runtime entries must occur in the application scan. The 21 build-only entries must stay outside the runtime graph and scan. Keep the GPUI, read-fonts and winnow library exclusions. Include the checked MPL sources with the notices. The general dependency policy remains separate.

A separate group of 17 additional identifiers requires the explicit `build` tag in the executable’s `.dep-v0` section. As with the 56 scan entries, these names and versions must stay out of both graphs and all compiler units. Reject a mismatch between embedded runtime data and Syft, missing build records, or any unrecognized identifier.

On 21 December 2026 the maintainer approved [three additional graph pins](../policy/gpui-intake/macos-inventory-graphs.json) for the Mac lockfile inventory only. Both Linux server graphs enable `snapshot-pages` on three local crates. The 247-entry browser graph replaces the former WASM client. Verify all five normal and build graphs in a fresh directory. Keep both original desktop hashes. These three inventory pins cannot authorize hosted artifacts or alter the general scanner.

The [Mac inventory check](../scripts/gpui-macos-inventory.mjs) retains the full npm and dual Cargo inventory, including vendored copies and inactive packages. Verify every root and shared entry against the application policy. For GPUI-only packages use the reviewed intake archives, grants and credits, with separate declaration checks for SDK holds. Reject missing, duplicated, conflicting or reclassified records. Scan every unique identity for advisories. This step grants no compiler or distribution rights. The protected build and the signed app must separately pass the direct DMG checks.

Of the ten [general Apple holds](../policy/apple-hold.json), eight match the exact compiled MIT decisions in this review. The GPUI lock excludes `objc2-exception-helper` and `objc2-web-kit`. The [direct DMG check](../scripts/gpui-macos-hold.mjs) pins the hold catalog, channel decisions and GPUI lock. It requires the eight exact versions in both graphs, the compiler output, the Syft inventory and the embedded data. It rejects either excluded package, including alternate versions and underscore aliases. Five older versions share names with the eight approved packages. Three have separate library decisions. `block2` 0.5.1 and `objc2-quartz-core` 0.2.2 have identifier-only decisions and must stay outside the graphs and compiler trace. Retain the disposition of all ten entries and these five related versions in the final report.

The approved direct DMG runtime graph contains 378 registry packages and seven local crates. Verify each feature set against the compiler. Compare the repository graph digest and the complete entry digest, including project versions, with the direct DMG record. The original desktop graph pin remains independent.

Keep Apple SDK files, dependency source exports, examples and tests outside this scope. The decision does not cover the Mac App Store, another architecture, the retired webview, publication or release credentials. The general [inventory controls](#cargo-inventory-restrictions) continue to apply outside this exact review.

### Windows x64 portable and NSIS

On 28 December 2026 Dadasco approved [113 exact GPUI decisions](../policy/gpui-intake/windows.json) at `ca60ebe` for the Windows x64 portable program and its NSIS installation. These cover 100 runtime and 13 build-only packages. Require the exact declarations, selections, notice hashes and archive checksums. Retain the GPUI and read-fonts library exclusions. Keep the two dual obligations and all supplementary credits, including the Windows renderer and AccessKit credits. Shared packages still require application approvals.

The [Windows preflight](../scripts/windows-distribution.mjs) checks all five platform graphs. Only the Windows review uses the new GPUI desktop hashes. The runtime has 350 registry packages and seven local crates. The native MSVC graph has 413 registry packages and includes host tools and build scripts. Require the exact full graph on Windows. The cross-build on macOS omits three build tools and one build feature combination for `windows-sys` 0.61.2. The [native Windows check](https://github.com/dadasco/kubecmdr/actions/runs/52378032737/job/162011021093) confirmed all 423 graph entries at `583e441`. The MSVC decision covers `vswhom` 0.1.0, `vswhom-sys` 0.1.3 and `winreg` 0.56.0 as build-only under their existing MIT approvals. Verify each feature combination against the trace. The three Linux and browser hashes cover inventory only. Preserve the general desktop pins, Apple holds and hosted release block.

The same review allows 89 exact identifiers in the executable’s cargo-auditable metadata. Require the 70 normal identifiers in the portable Syft scan and the other 19 only with the embedded build label. Check that all 89 remain absent from the runtime and build graphs and the compiler trace. These entries grant no rights to use code or ship sources. The separately approved build dependency `unicode-ident` 1.0.27 carries a normal metadata label and must stay outside the runtime graph.

Scan the complete lock inventory and the Windows package for advisories. Deliver verified notices for compiled packages and artwork with both downloads. No compiled package in this review requires an MPL source archive. Keep inactive archives out of the downloads. Any missing evidence, unexpected component, unresolved advisory or changed scope stops the [package check](../scripts/windows-supply.mjs). The decision excludes branch previews, other architectures, signing and publication.

### Hosted GPUI transition checks

On 26 December 2026 the maintainer approved the [exact inputs](../policy/gpui-intake/ci.json) from `5221883` for hosted CI only. The decision covers 21 input hashes and three runtime graph hashes. Any change to these inputs or graphs requires a new review. Existing license decisions and restrictions remain in force. The scanner must still verify the image, compiler records, notices and advisories. The CI report cannot approve distribution.

On 31 December 2026 the maintainer approved the 0.3.4 inputs at `90c13f1` for CI and separately for direct image verification. Only the product versions in package.json, package-lock.json, src-tauri/Cargo.toml and Cargo.lock changed. The other 17 files, graphs and dependency decisions are unchanged. The temporary dual-version PR comparison has ended.

On 1 January 2027 the maintainer approved the browser builder and Dockerfile together. Both checks require the complete 21-file set at `69af7ff`. The other 19 hashes, graphs and dependency decisions are unchanged. Test the [module boundaries](../scripts/runtime-scope.test.mjs) and repeat the [hosted checks](releasing.md#hosted-ci-evidence) before distribution.

For the browser builder change, the trusted base may check a separate PR checkout against either the current 21 inputs or the [reviewed replacement set](../scripts/gpui-ci.test.mjs). The replacement changes `Dockerfile` and `experiments/gpui-pods/bundle.mjs` together. The other 19 hashes must match. The laptop uses the CI policy only. The AMD64 PR job also checks the direct image inputs. Local release preparation and protected tags still require the current set. Remove this temporary comparison when the builder PR pins the replacement set in both policies.

Both native PR jobs run the hosted input tests. They check that the verifier accepts an ordinary file and rejects a symbolic link to it or a path through a linked directory, even when the bytes match the approved digest. The Windows test uses a directory junction for the linked parent. Creating the file link requires permission to create symbolic links.

The server uses the root Cargo lock. The GPUI browser has its own lock and CI inventory. Run the hosted scanner from the trusted base checkout against the candidate. Keep both checkouts separate and supply the base policy, the test image and its two compiler records as in the [dependency workflow](../.github/workflows/dependencies.yml). A tag, desktop scan, release preparation or candidate policy cannot use this CI scope.

The [GPUI verifier](../scripts/gpui-ci.mjs) checks the pinned build inputs, both Cargo locks, active features, archives, static artwork and font notices. It fetches the GPUI dependencies from the trusted checkout and compares the candidate graphs offline. The two Linux graphs and the browser graph have separate CI digests. Both desktop pins remain unchanged. The browser compiler trace must contain the expected library and build script feature combinations. The hosted check compares the embedded module with the trace and exercises its entry point over HTTPS.

Keep the additional GPUI inventory, notices, MPL sources and advisory results private. The report lists CI targets separately and supplies no verified distribution targets. Missing scans, scope changes, input drift and active holds block verification. For a change to the checker or its inputs, run the [focused tests](../scripts/gpui-ci.test.mjs) and repeat the HTTPS and authenticated stream checks against the GPUI client. The pinned workflow pair is unchanged. Review its dependency selection separately so that changes to the GPUI verifier, browser bundler and bridge continue to trigger a full scan.

### Hosted Linux image with GPUI

On 29 December 2026 Dadasco approved the [direct image scope](../policy/gpui-intake/hosted.json) at `d1ef81e`. It covers Linux musl on ARM64 and AMD64 with the embedded WebAssembly client. The 21 input hashes and three runtime graph pins are independent of CI. The [0.3.4 input review](#hosted-gpui-transition-checks) replaces the four product version hashes for this channel. Reassess any further input or version change before a release. Retain all general application, desktop and SDK restrictions.

The browser builds 294 registry packages. Shared versions still need application decisions. The separate review covers 127 runtime and 16 build-only versions, including both MIT and Apache texts for four packages. Keep GPUI 0.3.0 and read-fonts 0.37.0, 0.41.0 and 0.47.0 limited to their reviewed library builds. Verify the font files, the renamed Inter subset, both font licenses and the Lucide and Feather notices. Keep the full GPUI lock inventory, inactive MPL archives and SDK review material private. Ship the compiled browser inventory and notices alongside the root and image reports.

The [release check](../scripts/hosted-distribution.mjs) compares the full Cargo build graphs and actual compiler output. The Mac and GNU Linux graphs include four host tools from pest_stack_guard. The native Alpine build omits stacker, psm, ar_archive_writer and object. Require 250 unique ARM64 or 251 AMD64 package and feature combinations plus 298 for the browser. Confirm each architecture independently against its actual trace and check the embedded module bytes. A predicted graph alone grants no clearance.

The [AMD64 PR check](../.github/workflows/hosted-amd64.yml) uses the base revision’s scanner and distribution decisions. It checks the compiler graphs, matches the embedded module and server digests to the scan, and independently checks the browser notices and runtime graphs. Require both CI targets, zero errors and an empty distribution target list. Investigate any discrepancy before changing a pin. Keep the release and publication holds in force.

Use the [direct download procedure](releasing.md#verify-hosted-downloads). Preserve the complete Debian source and notice sets, required MPL sources and advisory checks. This decision excludes registry delivery, standalone browser bundles, other architectures, signing and publication.

### Cargo inventory restrictions

The [scope rules](../scripts/restrictions.mjs) apply to the following exact records. An inventory exception grants no permission to compile, link, vendor or redistribute the dependency code or sources.

| Scope | Locked crates | Allowed evidence |
| --- | --- | --- |
| `lockfile-only` | `dbus` 0.9.12 and `libdbus-sys` 0.2.7 | Resolution and inventory. Retain both binding texts, credits and upstream vendor provenance. No native D-Bus library or vendored feature. |
| `lockfile-only` | objc2-cloud-kit, objc2-core-data, objc2-core-image, objc2-core-location, objc2-core-text, objc2-ui-kit and objc2-user-notifications 0.3.2 | Resolution and inventory only. Preserve the Apple SDK caveat and all applicable supplemental notices. |
| `identifier-only` | objc2-core-graphics and objc2-io-surface 0.3.2 | Also permit the two identifiers in cargo-auditable metadata at the main executable of the arm64 macOS app. |

Verify each archive and upstream revision, full notices and credits. For libdbus-sys verify the submodule revision, 304 relative paths and file hashes, and the original COPYING text. Check offline normal and build graphs for the two desktop targets, both Linux musl server targets and browser WASM. Check [compiler artifacts](../scripts/compiler.mjs) including build scripts against the lockfile, release features and payload digest. Compare runtime units including dependency features with the [reviewed graph hashes](../policy/runtime-graphs.json) and the actual compiler records. Compute them with `graphHash(runtimeUnits(directory, target))` from the scope rules, using a fresh temporary directory outside the checkout. The normal runtime graph omits host proc macros. Check those separately in the full build graph and compiler trace. Review any graph change before updating the pins. Keep Syft’s first-party Windows PE records in the artifact inventory. Only recognize an application named kubecmdr at the locked desktop version and exact portable or setup location with the PE cataloger metadata and no package URL. Require separate Cargo evidence for the portable executable. Verify the browser module embedded in the server. Reject missing evidence, unexpected targets or files, and new native dependencies pending review. Keep Linux and BSD desktop builds outside this approval. Repeat the checks in a clean trusted release environment. Build logs supplied by a PR alone cannot attest to the release binaries.

The [ten Apple holds](../policy/apple-hold.json) block macOS distribution through the general scanner. Only the [direct Apple Silicon DMG](#direct-apple-silicon-dmg) has a separate verification path. These entries grant no package approval. Keep them in the shared inventory, advisories, SBOM and notices. Verify their exact versions, archive checksums, upstream revisions, declared terms, SDK caveats and inherited credits. Supplemental project notices preserve their own dates.

A lockfile-only scan may pass and reports an empty `verifiedTargets` list. It supplies no distribution evidence. Windows and hosted scans require complete target and payload evidence. Reject these ten crate names in non-Apple runtime graphs, compiler records (including build units) or scanned files. Check the embedded browser module together with its Linux server. Any general scan including macOS stays blocked. Inspect `verifiedTargets` and `macosDistributionHolds` in `report.json`. Review the actual agreements, distribution channel, binding inputs and notices together before changing the hold in a reviewed PR. Enrollment alone does not lift it.

### Embedded code and supplemental notices

Only two reviewed crates use `retain-all`. Preserve the exact declaration and archive checksum. Pin each root text in `noticeSHA256`, every supplemental document in catalog order in `supplementalSHA256` and the complete catalog credit in `attributionSHA256`. Keep the original text and all approved obligations in the delivered notices. A single license selection cannot replace these records.

- `brotli-decompressor` 6.4.2 requires the BSD-3-Clause root license, the Google credit, supplemental MIT terms and the Brotli Authors license, including the original non-endorsement conditions.
- `minimal-lexical` 0.2.1 requires both Apache-2.0 and MIT texts, the Go BSD notice in `LICENSE.md`, the four Sun permission headers and the upstream conversion credits. Recheck features and provenance when the build changes.

### Retaining both license texts

For `downcast-rs` 1.2.1, `equivalent` 1.0.3, `fnv` 1.0.7, `pollster` 0.4.0 and `serde_plain` 1.0.2, preserve the original declaration, including spacing. Set `treatment` to `retain-both` with both `obligations` and the individually reviewed SHA-256 values for `LICENSE-APACHE` and `LICENSE-MIT`. Omit `selected` and `choiceSource`. The checker requires both original files and their complete texts in the generated notices. This decision applies only to the exact approved packages. It does not interpret other slash declarations.

Preserve author credits, attribution and applicable NOTICE content. At release, inspect any local changes for required modification notices, confirm both sets of terms are delivered and review new upstream notices before updating any hash.

### Additional evidence for the sixth review

- Only `asn1-rs-impl` 0.2.0, `foreign-types-macros` 0.2.4 and `foreign-types-shared` 0.3.1 may use `repository-root/README.md`. This exception to step 3 requires explicit review of the parent grant for each subcrate. Compare every published Rust file and original manifest to the clean upstream commit. Preserve both license texts. The checker verifies the archive checksum, Cargo revision, subdirectory, original manifest hash and separately pinned [parent README](../policy/repository-grants.json). A slash alone still grants no choice.
- Only `tzdata` and `tzdata-legacy` 2026f-0+deb13u1 may use the reviewed public-domain determination. At intake, verify package and source hashes against Debian’s signed indexes. Compare package contents with both base images. Record the Debian archive hashes and ordered uncompressed base layer hashes in the [runtime pins](../policy/runtime.json). Recheck these against the pinned OCI index, platform manifests and configurations on every change.
- At scan time the checker matches the package hashes against those trusted records. It verifies all layers of one saved Linux amd64 or arm64 image and permits only the server executable above the reviewed base. Syft reads that same archive. Both exact package IDs must appear. Unknown platforms, extra files, changed layers and missing evidence block release. Replacing a pin requires fresh approval.

### Hosted Debian source and notice requirements

The ninth review covers only the independent files of `netbase` 6.5, `base-files` 13.8+deb13u8 and `ca-certificates` 20250419+deb13u1 in the pinned Linux base. Keep the two architecture records for base-files separate. Preserve every declared term and copyright, the GPLv2 text, later-version options, verbatim license copies and the Mozilla terms. Apply the upstream terms to those files. Review any linking, modification, new build or other distribution separately. These approvals grant no general exception for GPL components in application code.

At intake authenticate source and binary hashes against Debian’s signed indexes. Review [the file mapping](../policy/debian-files.json), packaging transformations and [ordered Mozilla fingerprints](../policy/certs.json). The runtime policy pins the SHA-256 of each exact approval serialized by `JSON.stringify`. Retain the approved field order. Verify the served files against the matching [platform](../policy/runtime.json). Require all five approved Debian packages once per image, the 50 reviewed regular files, the certificate bundle and the verified filtered root. Reject changed packages, credits, notices or source archives. Never refresh hashes automatically after a mismatch.

The [staging check](../scripts/debian.mjs) fetches three Debian descriptors and three matching source archives, retains build rules and reconstructs the CA bundle from 148 ordered certificates. If a pinned file disappears, stop and review an authenticated mirror. Supply the entire source and notice set through the same download directory as the image. See [GPLv2 sections 2 and 3](https://spdx.org/licenses/GPL-2.0-only.html), [MPL 2.0 section 3](https://www.mozilla.org/en-US/MPL/2.0/) and the [hosted release procedure](releasing.md#verify-hosted-downloads).

### Exclude media-types

Keep `media-types` 13.0.0 blocked. The [image build](../Dockerfile) removes its four files and two bookkeeping entries in an intermediate stage. Only the filtered root and the server layer may carry files. BuildKit may insert one empty WORKDIR tar between them. The checker accepts exactly two 512-byte zero blocks for that layer and verifies its hash. The removed blob must never appear in the distribution. Do not export build caches or intermediate images.

For each architecture authenticate the pinned parent and save its single-platform OCI archive. Run `python3 -I -B scripts/verify_runtime.py --parent PARENT.tar`. This verifies the parent manifest, configuration and all 13 ordered layer hashes, omits the exact fifth layer and compares the remaining paths, file hashes, types, ownership, permissions and link targets against `filteredRoot`. Review the two output pins before promotion. The Debian approvals refer to the upstream index and platform provenance. The final image and archive receive their own hashes. A changed parent, exclusion or resulting root needs a new review. Test all four embedded content types and the authenticated proxy on both platforms.

### Collect supporting material

Never infer approval from usage. Verify extracted texts and attribution against upstream, including separate NOTICE files. The trusted [attribution catalog](../policy/attributions.json) supplies missing credits and texts. It grants no permissions. The checker reads it beside the trusted script. Manual entries in the trusted policy’s `evidence` take precedence and must include the complete replacement record with full `notice` text. Resolve conflicts at the source. Keep private assessment details outside Git.

### Maintain the attribution catalog

1. Inspect the exact package archive and compare its checksum with the lockfile. Key each record by versioned package URL, including encoded versions and architecture qualifiers. Copy the declared `license` and lockfile `integrity` (Cargo checksum or npm integrity string). For Debian use the pinned final Dockerfile `runtime` and verify the actual image’s copyright files on each architecture. The OS descriptor stays in CycloneDX alongside the separately checked Debian packages.
2. Copy the attribution with its `source`. Preserve undated copyright statements. Where no named holder is supplied, distinguish package authors and upstream project links from copyright claims. Verify those credits manually before approval. Never fill in a missing holder or year by guessing.
3. For omitted texts inspect the upstream revision in `.cargo_vcs_info.json`, the matching release or the corresponding parent npm package. Verify each optional npm tarball against its SHA-512 lock value, including platforms absent locally. Save supplemental files in `policy/notices/` with LF endings. Index each filename by its full SHA-256 in `documents`. Reference that digest and the source path or URL from each package. Keep original NOTICE and copyright material alongside the texts.
4. Rerun the scan and inspect `THIRD-PARTY-NOTICES.txt`. Review the catalog independently before relying on it in the trusted checkout. Recheck every changed version, digest and expression. A successful inventory only means evidence is present.

Review the same-version Rolldown and Tauri parent licenses for native binaries whose archives omit them. Check the Apple SDK caveats in objc2, standard terms supplied separately from project credits, and the V8 terms embedded in stackback. Review Debian’s custom labels and any source distribution obligations individually. Keep these questions open until Dadasco records its decisions.

Syft 1.38.0 inspects built payloads. Grype 0.104.1 scans CycloneDX reports locally using a downloaded advisory database. The script checks scanner downloads against pinned SHA-256 digests on Linux x64, macOS arm64 and Windows x64. Investigate unavailable or incomplete scans before proceeding. Recheck tool versions and hashes during routine policy review.

The artifact scan must identify both the application crate and locked dependencies at the expected executable path. A helper binary cannot satisfy this check. Duplicates with different integrity or license values block release. Keep all distinct notices for matching identities. Supply reviewed attribution if the files lack a clear dated copyright holder. A NOTICE file alone cannot replace missing license text.

## Findings and review

Review advisories on dependency changes and daily under the planned checks. Triage scope and reachability, assign an owner, update or mitigate, retest and document closure. Use [private reporting](../SECURITY.md) for sensitive findings. Block unreviewed licenses and high or critical findings. A maintainer exception must record the specific component and versions, rationale, mitigation, approver, owner, expiry and follow-up. Reassess on changes or expiry. Exceptions cannot waive legal obligations.

For a security exception, record the versioned package URL in `id`, advisory identifier in `finding`, `owner`, `reason` including mitigation and follow-up, maintainer `approvedBy` and exclusive UTC date `expires` (YYYY-MM-DD) in `exceptions`. Verify approval in the trusted review record. Coordinate disclosure and patch timing privately with upstream and affected operators.

Dadasco maintainers review this policy at least annually and after material distribution changes. Record the date, owner, inventory gaps, exceptions and corrective work in the review PR.
