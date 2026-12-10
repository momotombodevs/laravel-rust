// @ts-check
import starlight from '@astrojs/starlight';
import { defineConfig } from 'astro/config';
import packagePages from './src/integrations/package-pages.mjs';

const site = 'https://momotombodevs.github.io';
const base = '/laravel-rust';
const repository = 'https://github.com/momotombodevs/laravel-rust';

export default defineConfig({
	site,
	base,
	trailingSlash: 'always',
	integrations: [
		packagePages({ repository }),
		starlight({
			title: 'Laravel Rust Packages',
			description:
				'Community packages for Laravel Rust by Momotombo Devs: PDF merging, Sentry, Clockwork, authentication logs, translations, HTML minification and Wallet passes.',
			favicon: '/favicon.svg',
			social: [{ icon: 'github', label: 'GitHub', href: repository }],
			editLink: { baseUrl: `${repository}/edit/main/website/` },
			lastUpdated: true,
			customCss: ['./src/styles/theme.css'],
			head: [
				{ tag: 'meta', attrs: { property: 'og:image', content: `${site}${base}/og.png` } },
				{ tag: 'meta', attrs: { property: 'og:image:width', content: '1200' } },
				{ tag: 'meta', attrs: { property: 'og:image:height', content: '630' } },
				{ tag: 'meta', attrs: { property: 'og:image:alt', content: 'Laravel Rust Packages by Momotombo Devs' } },
				{ tag: 'meta', attrs: { name: 'twitter:card', content: 'summary_large_image' } },
			],
			sidebar: [
				{ label: 'Start here', items: [{ slug: 'getting-started' }] },
				{ label: 'Packages', items: [{ autogenerate: { directory: 'packages' } }] },
			],
		}),
	],
});
