# Third-party notices

Original desktop additions: MIT + NO CLAUDE (MITNC-1.0). The following material is excluded from that license and retains its own terms.

- Freefall v0.3.1, MIT: [upstream repository and license](https://github.com/walidboulanouar/freefall/tree/v0.3.1). License preserved in [LICENSE-UPSTREAM](LICENSE-UPSTREAM). The Linux and Windows packages contain a source derivative of pinned upstream v0.3.1 with narrow timer, display-only observer and fresh desktop consent patches. Inherited source and its original license remain MIT. The original desktop patch additions are covered by the desktop license; source and patch SHA-256 provenance is distributed with the build.
- GSAP and Flip 3.15.1: original distribution and notices in [ui/vendor](ui/vendor/NOTICE.txt), subject to the [GSAP Standard No Charge license](https://gsap.com/standard-license/). They are not relicensed under MIT.
- DM Sans, Lora and Inter: license files in [ui/fonts](ui/fonts).
- Provider brand artwork: [ui/brands/NOTICE.txt](ui/brands/NOTICE.txt). The marks identify providers; no endorsement or affiliation is claimed.
- OpenCode CLI 2.6.7 Linux x64 and Windows x64, MIT: [official source and license](https://github.com/anomalyco/opencode/tree/v2.6.7), obtained from the respective pinned official npm platform archives. The packaged executable is verified against the exact release archive and executable SHA-256 digests and retains the upstream license in [LICENSE-OPENCODE](LICENSE-OPENCODE). The optional compatibility runtime uses an isolated private profile rather than updating the installed OpenCode.
- OpenCode transport package metadata, MIT: [pinned generated capability table](https://github.com/anomalyco/opencode/blob/16cf4bee32b7d609fbd7e6116464d10e2fff60dc/packages/core/src/provider-packages.generated.ts), filtered to language/Chat Completions/API-key declarations; verified direct endpoint defaults and legacy SDK aliases are Freefall adapter metadata. Upstream license retained in [LICENSE-OPENCODE](LICENSE-OPENCODE).
- Rust dependencies: license terms remain those declared by their respective packages; versions are pinned in [Cargo.lock](src-tauri/Cargo.lock).

## Hyprland global shortcuts protocol

[Upstream protocol](https://github.com/hyprwm/hyprland-protocols/blob/main/protocols/hyprland-global-shortcuts-v1.xml), vendored XML SHA-256 `00a2f728602c160cdaf67a5be61d1a503fcc0d95323456dbb2a6fa83b299d915`. The protocol definition is distributed under its original BSD-3-Clause terms.

```
Copyright © 2022 Vaxry
    All rights reserved.

    Redistribution and use in source and binary forms, with or without
    modification, are permitted provided that the following conditions are met:

    1. Redistributions of source code must retain the above copyright notice, this
       list of conditions and the following disclaimer.

    2. Redistributions in binary form must reproduce the above copyright notice,
       this list of conditions and the following disclaimer in the documentation
       and/or other materials provided with the distribution.

    3. Neither the name of the copyright holder nor the names of its
       contributors may be used to endorse or promote products derived from
       this software without specific prior written permission.

    THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
    AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
    IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
    DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
    FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
    DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
    SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
    CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
    OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
    OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
```
