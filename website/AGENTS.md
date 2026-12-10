# Package website

The documentation site for the crates in `../crates/`, built with [Astro](https://docs.astro.build) and [Starlight](https://starlight.astro.build). It is static HTML: Starlight writes the title, description, canonical URL, Open Graph tags and sitemap of every page.

## How package pages are built

A package page is never written by hand. `src/integrations/package-pages.mjs` builds `src/content/docs/packages/<directory>.md` (gitignored) on every `dev` and `build` from two sources:

- `src/packages/<directory>.md`: the website's own part. Its frontmatter holds the page `title` and meta `description` (at most 160 characters, or the build fails), the sidebar `order`, and `ports` and `portsUrl` for the PHP package it ports. Its body is a short lead about when to use the package, a `{{readme}}` line, and the "Frequently asked questions" section.
- `../crates/<directory>/README.md` and `Cargo.toml`: the API documentation, the crate name and the version. The README's title and badges are dropped, GitHub alerts become Starlight asides, and relative links point to GitHub.

The build fails when a crate has no `README.md` or no `src/packages/<directory>.md`, when its `Cargo.toml` `homepage` isn't its page's URL (crates.io links to the site from it), or when a page has no crate. A new crate gets its page in the same change.

Relative links are rewritten outside code only, and only in the inline form `[text](path)`: a link with a title or a reference-style definition stays relative and breaks on the site.

Write the lead and the answers from what the README and the code say. When the README changes what a package does, check that page's answers too.

## Other pages

- `src/content/docs/index.mdx`: the home page. Its package cards come from the generated pages.
- `src/content/docs/getting-started.mdx`: installing and configuring. Its compatibility table is `src/components/Compatibility.astro`, computed from the workspace `Cargo.toml`, so it needs no edits; the build fails if a crate stops inheriting `rust-version` or `laravel-rust` from the workspace.

## Commands

```shell
npm ci
npm run dev
npm test
npm run build
```

`npm test` covers the page generator, and `npm run build` validates every page's frontmatter and fails on a broken generator input. Run both. `.github/workflows/website.yml` runs both on every pull request, so its `Build` check can be required, and on pushes to `main` that change one of the site's inputs. A new input outside `website/` goes in that workflow's `push` paths.

## Deploy

The site is a static-assets Worker on Cloudflare, `laravel-rust` in the Momotombo Devs account, served at https://laravel-rust.momotombo.dev. `cloudflare.config.ts` holds its name, custom domain and 404 handling; `site` in `astro.config.mjs` must match the domain. After a change reaches `main`, deploy from that commit:

```shell
npx cf auth login
npm run deploy
```

Deploying publishes to production, so do it only when asked.
