// The UDSpace docs site. Pages live in src/content/docs; Ukrainian pages in src/content/docs/uk.
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';

const repo = 'https://github.com/VasylHerman/UDSpace';

export default defineConfig({
	site: 'https://vasylherman.github.io',
	base: '/UDSpace',
	trailingSlash: 'always',
	integrations: [
		starlight({
			title: 'UDSpace',
			description: 'A keyboard-driven tiling window manager',
			defaultLocale: 'root',
			locales: {
				root: { label: 'English', lang: 'en' },
				uk: { label: 'Українська', lang: 'uk' },
			},
			social: [{ icon: 'github', label: 'GitHub', href: repo }],
			editLink: { baseUrl: `${repo}/edit/main/docs/` },
			customCss: ['./src/styles/custom.css'],
			sidebar: [
				{
					label: 'User guide',
					translations: { uk: 'Посібник користувача' },
					items: ['install', 'configuration', 'commands', 'window-rules', 'monitors', 'linux'],
				},
				{
					label: 'Project',
					translations: { uk: 'Проєкт' },
					items: [
						'roadmap',
						'design',
						{
							label: 'Decisions',
							translations: { uk: 'Рішення' },
							collapsed: true,
							items: [{ autogenerate: { directory: 'decisions' } }],
						},
						'development',
					],
				},
			],
		}),
	],
});
