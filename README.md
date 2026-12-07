# Стопка

Лаунчер сайтов для Mac. Каждый сайт открывается своим окном и своей иконкой в Dock, а не вкладкой в браузере.

Список приложений, размер окна и вход хранятся на этом компьютере.

## Скачать

Версия 0.1.0 для Mac с процессором Apple Silicon:

[Stopka_0.1.0_aarch64.dmg](https://github.com/leaalex/stopkka/releases/download/v0.1.0/Stopka_0.1.0_aarch64.dmg)

[Все файлы релиза](https://github.com/leaalex/stopkka/releases/tag/v0.1.0)

Сборка не нотаризована Apple. При первом запуске открой приложение правой кнопкой и выбери «Открыть».

## Сборка из исходников

Нужны Rust и pnpm.

```bash
pnpm install
pnpm tauri build
```

Готовое приложение появится в `src-tauri/target/release/bundle/macos`.
