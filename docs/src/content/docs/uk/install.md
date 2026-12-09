---
title: "Встановлення"
---

:::caution
UDSpace перебуває на ранній стадії розробки. Зараз встановлюється лише програма командного рядка
`udspace`; сам менеджер вікон ще не реалізовано. Дивіться
[стан і план робіт](../roadmap/) (англійською).
:::

## Homebrew (macOS)

```sh
brew install --cask vasylherman/tap/udspace
```

Це встановлює готовий універсальний бінарний файл (Apple silicon та Intel). Нічого не компілюється,
тож Xcode чи Command Line Tools не потрібні. Щоб оновити:

```sh
brew upgrade --cask udspace
```

Перевірте, що встановлено:

```sh
udspace --version
udspace --config-path
```

Коли з'явиться сам менеджер вікон, вам також треба буде надати UDSpace дозвіл **Accessibility**
(System Settings → Privacy & Security → Accessibility).

## Завантаження

Усі версії є на [сторінці релізів](https://github.com/VasylHerman/UDSpace/releases), поруч із
кожним архівом лежить файл із контрольною сумою.

## Із вихідного коду

Потрібен [mise](https://mise.jdx.dev): він сам встановить зафіксовану версію Rust.

```sh
git clone https://github.com/VasylHerman/UDSpace
cd UDSpace
mise install
mise run build
```

Бінарний файл з'явиться в `target/release/udspace`.

## Видалення

```sh
brew uninstall --cask udspace
```
