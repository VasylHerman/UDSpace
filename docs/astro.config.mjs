// The UDSpace docs site. Pages live in src/content/docs; Ukrainian pages in src/content/docs/uk.
import { defineConfig } from 'astro/config';
import starlight from '@astrojs/starlight';
import starlightLlmsTxt from 'starlight-llms-txt';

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
			// The picture that link previews show for every page; the start page sets its own tags.
			head: [
				{ tag: 'meta', attrs: { property: 'og:image', content: 'https://vasylherman.github.io/UDSpace/og.png' } },
				{ tag: 'meta', attrs: { name: 'twitter:card', content: 'summary_large_image' } },
			],
			// Plain-text copies of the docs for AI agents: llms.txt, llms-full.txt, llms-small.txt.
			plugins: [
				starlightLlmsTxt({
					details:
						'UDSpace is a keyboard-driven tiling window manager. Version 1 runs on macOS 26 or later; Ubuntu Desktop 24.04 and 26.04 with GNOME on Wayland are supported too. Install it on macOS with `brew install --cask vasylherman/tap/udspace`. Config is one TOML file at ~/.config/udspace/udspace.toml.',
					demote: ['decisions/**', 'development'],
				}),
			],
			sidebar: [
				{
					label: 'User guide',
					translations: { uk: 'Посібник користувача' },
					items: ['install', 'getting-started', 'preset', 'configuration', 'commands', 'cli', 'menu-bar', 'window-rules', 'monitors', 'files', 'troubleshooting', 'linux'],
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
