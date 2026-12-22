# Mermaid (public manual only)

| Field | Value |
|-------|-------|
| Project | Mermaid |
| Maintainer | Knut Sveidqvist and contributors |
| Repository | https://github.com/mermaid-js/mermaid |
| Home page | https://mermaid.js.org |
| License | MIT License |
| License file | [../licenses/MIT.txt](../licenses/MIT.txt) |
| Version pinned | `11.17.2` (npm `mermaid@11.17.2`, integrity `sha512-V6K3C8EBdEsPFZXSKMJe6ppQOENxuHARr9GvHX4hh47lAbhMRD9qf4oEK7LoaRQxULMa80/qt5gHO73aCleBBg==`) |
| SPDX identifier | `MIT` |

## Where it is

Only on the public manual, `sws.soligo.net/manuale/` (phase S1, 18-12-2026). It is
**not** part of ClearHMI: no panel image, no package and no IDE contains it. So it is
in this subfolder and not in `THIRD-PARTY-NOTICES.txt`
(`scripts/licenze_terze_parti.py` reads only the `*.md` files of `third-party/`).

`scripts/manuale/genera_sito.sh` downloads the npm archive at build time, checks
its integrity, and copies two files into the site:

- `assets/sws/mermaid.min.js` (`package/dist/mermaid.min.js`), loaded only by the
  pages with a diagram (`scripts/manuale/tema/main.html`);
- `assets/sws/mermaid-LICENSE.txt` (`package/LICENSE`), the licence text next to it.

No copy is in git. The version and the integrity are in `genera_sito.sh`;
`scripts/check_manuale_privacy.sh` checks that this file names the same version.

## Libraries inside the file

`mermaid.min.js` is a bundle. It contains its dependencies, among them d3 and
d3-sankey (ISC), dagre-d3-es, cytoscape, khroma, marked, stylis, dayjs, katex,
roughjs, lodash-es and langium (MIT), chevrotain (Apache-2.0) and DOMPurify
(Apache-2.0 or MPL-2.0). All are permissive. The bundle keeps their licence
comments («Bundled license information»).

## Copyright notice

Copyright (c) 2014 - 2022 Knut Sveidqvist

## Modifications

None. The file is the one of the npm package, byte for byte.
