# Notepad. product website

The Turkish and English pages are generated from the project guides, Rust language registry, and the latest stable GitHub release. No server or external scripts are required at runtime.

## Local build

Use Node 22 and GitHub CLI from this directory. In PowerShell run

```powershell
gh api repos/murathalacoglu-eng/notepad-dot/releases/latest | Set-Content -Encoding utf8 release.json
npm ci --ignore-scripts
npm run build
```

Serve the output under `/notepad-dot/` to match GitHub Pages. The build validates all internal links and checks that each package has its own checksum. Both `release.json` and `public/` are ignored.

## Maintenance

- The Pages workflow runs when relevant files change on main, after successful releases and on manual dispatch. If a commit skips Actions, use the manual workflow to refresh guide content.
- Update the bilingual text in `pages.mjs` when adding a feature. The Turkish guide incorporates the editor documents in `docs/`. Keep the README section headings used in `build.mjs` in sync.
- Changes to the interface language list require a new entry in the website language catalog. The build compares the catalog with the Rust source.
- Check the download links, mobile menu, code sample, guide search, profile filter, language switcher, `sitemap.xml`, `llms.txt` and `product.json` after deployment. The social preview is a static 1200 × 630 image.
