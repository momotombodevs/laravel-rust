import { defineConfig } from 'cf/config';

export default defineConfig({
	worker: {
		name: 'laravel-rust',
		compatibilityDate: '2026-12-09',
		assets: { notFoundHandling: '404-page' },
		domains: ['laravel-rust.momotombo.dev'],
		workersDev: false,
		previewUrls: false,
	},
});
