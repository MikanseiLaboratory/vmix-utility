// @ts-check
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

export default defineConfig({
	site: 'https://vmix-utility.mikansei.dev',
	integrations: [
		starlight({
			title: 'vmix-utility',
			description: 'vMix の準備と操作を助けるデスクトップアプリの使い方',
			defaultLocale: 'root',
			locales: {
				root: { label: '日本語', lang: 'ja' },
			},
			social: [
				{
					icon: 'github',
					label: 'GitHub',
					href: 'https://github.com/MikanseiLaboratory/vmix-utility',
				},
			],
			editLink: {
				baseUrl: 'https://github.com/MikanseiLaboratory/vmix-utility/edit/master/docs/',
			},
			sidebar: [
				{ label: 'はじめに', link: '/' },
				{
					label: 'アプリの画面',
					items: [{ autogenerate: { directory: 'guide' } }],
				},
				{ label: 'Multiviewer', slug: 'multiviewer' },
				{ label: 'マルチビュープリセット', slug: 'presets' },
				{ label: 'Stream Deck から操作する', slug: 'streamdeck' },
			],
		}),
	],
});
