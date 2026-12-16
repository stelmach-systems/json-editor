![JSON Editor · macOS 15+ · Apple Silicon](../../docs/assets/banner.svg)

[English](../../README.md) · [Polski](../../docs/i18n/README.pl.md) · [Deutsch](../../docs/i18n/README.de.md) · [Español](../../docs/i18n/README.es.md) · [Italiano](../../docs/i18n/README.it.md) · [Français](../../docs/i18n/README.fr.md) · **Português** · [Українська](../../docs/i18n/README.uk.md) · [日本語](../../docs/i18n/README.ja.md) · [简体中文](../../docs/i18n/README.zh-CN.md) · [한국어](../../docs/i18n/README.ko.md)

# JSON Editor

JSON Editor é um editor local para macOS voltado a respostas de APIs, configurações e dados exportados. Altere um valor diretamente na árvore e confira o resultado no texto. O índice em Rust aponta para o original e preserva os dígitos dos campos vizinhos, a ordem e as chaves repetidas.

**Versão preliminar · 0.1.4**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](../../LICENSE)

**[Baixar para Apple Silicon · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.4/JSON-Editor-0.1.4-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

Abra o DMG e arraste JSON Editor para Aplicativos. Verifique as atualizações em About. A Apple não notarizou esta versão e o macOS pode bloquear a abertura.

[Como executar](#start) · [Exemplo](#orbit) · [Ferramentas](#tools) · [Arquivos grandes](#size) · [Atalhos](#keys) · [Desenvolvimento](#dev) · [FAQ](#faq)

> O código-fonte está disponível no GitHub. Faça uma cópia dos arquivos importantes. Os testes no M4 e no macOS 15 ainda estão pendentes. A interface está em inglês e polonês, com tema claro, escuro ou do sistema.

![O mesmo campo no texto e na árvore](../../docs/assets/editor.svg)

<a id="start"></a>

## Como executar

Em um Mac com Apple Silicon e macOS 15 ou superior, instale estas ferramentas.

- Xcode Command Line Tools (`xcode-select --install`)
- [Rust](https://rustup.rs/) · stable
- [Node.js](https://nodejs.org/) 22.13+ · npm

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

Use ⌘O ou arraste um arquivo para a janela. Para usar a Visualização Rápida, instale o Xcode, pare o servidor com Control‑C e execute estes comandos em `app/`.

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## Exemplo

1. Abra [orbit.json](../../examples/orbit.json) e expanda `probes`. O segundo objeto é Europa.
2. Pressione ⌘P e procure `$.probes[1].online`. A árvore se expande e o texto destaca `false`.
3. Altere o valor para `true`. Confira se `9007199254740993` e `2.370` foram preservados. Copie o caminho como JSONPath, JSON Pointer, jq ou JavaScript.

![Três caminhos para o campo online](../../docs/assets/paths.svg)

4. Desfaça com ⌘Z, abra [orbit-next.json](../../examples/orbit-next.json) e escolha as duas abas com ⌘D. **Data** mostra uma diferença. **Lines** também detecta espaços. Use a seta para aplicar uma alteração por vez.

![Comparação com um único valor alterado](../../docs/assets/compare.svg)

<a id="tools"></a>

## Ferramentas

**Edição.** Mova e duplique campos, mude o tipo e ordene listas por campo. Confira a prévia das correções e substituições. Formate ou compacte o trecho selecionado.

**Exploração.** Filtre a árvore, adicione marcadores e pesquise `$.probes[*].name`. Há suporte parcial a JSONPath. Use o jq local ou filtre uma tabela e exporte o CSV na ordem exibida.

**Validação.** Escolha um JSON Schema local, um dos quatro incluídos ou baixe um esquema do SchemaStore. As referências locais podem abrir arquivos JSON na pasta do esquema e nas subpastas. Gere tipos TypeScript e modelos Swift Codable com base em um exemplo.

**Formatos.** JSON, JSONC, JSON5 e JSON Lines têm regras próprias. Edite o texto em YAML, TOML e XML com uma árvore somente para leitura. Inspecione JSON dentro de strings, datas Unix e Base64.

**Histórico.** Compare abas, arquivo em disco, Git HEAD ou até 100 versões locais. Use ⌘S para gravar a versão restaurada. A comparação de dados mostra até 200 diferenças por página.

O editor salva rascunhos enquanto você digita. Se um rascunho estiver corrompido, ele tenta recuperar a aba da cópia local anterior da sessão. Confira o aviso e o texto recuperado antes de salvar.

<a id="size"></a>

## Arquivos grandes

Até 20 MiB, o texto e a árvore abrem juntos. Acima disso, ou acima de 10 MiB com uma linha maior que 1 MiB, a árvore editável tem prioridade. Acima de 1 000 000 000 bytes, a leitura é feita em páginas de 64 KiB, sem edição. A medição inclui apenas análise e indexação.

[jsonbench](../../scripts/bench-macos.sh) · Apple M5 · macOS 27.0.1 · 99 MiB · 5 333 331 nodes · 159.39 ms (Rust parser + index, n = 1)

Para árvores com milhões de linhas, escolha a profundidade ao lado do filtro. O editor registra uma posição a cada 512 linhas e reconstrói as linhas visíveis durante a rolagem.

<a id="local"></a>

## Privacidade

Sem conta nem telemetria. Rascunhos e histórico podem conter cópias completas. A importação por URL e o download de esquemas usam a rede a pedido do usuário. A verificação manual compara a versão e o número da compilação com os da branch `main` no GitHub sem baixar um instalador.

<a id="keys"></a>

## Atalhos

| Teclas | Ação |
| --- | --- |
| <kbd>⌘K</kbd> | Comandos |
| <kbd>⌘P</kbd> | Buscar caminho |
| <kbd>⌘D</kbd> | Comparar |
| <kbd>⌘F / ⇧⌘H</kbd> | Buscar / substituir |
| <kbd>⇧⌘F</kbd> | Formatar |
| <kbd>⇧⌘I</kbd> | Inspecionar |
| <kbd>⇧⌘O</kbd> | Organizar |
| <kbd>⇧⌘B</kbd> | Marcador |
| <kbd>⌘[ / ⌘]</kbd> | Voltar / avançar |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | Texto / árvore |

<a id="dev"></a>

## Desenvolvimento

Após executar `npm ci` em `app/`, rode os testes na raiz do projeto com Xcode, Python 3 e OpenSSL.

[jsoncore](../../crates/jsoncore) · [Tauri 2](../../app/src-tauri) · [React / TypeScript / CodeMirror 6](../../app/src) · [Quick Look](../../app/quicklook)

```sh
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
(cd app && npm test && npm run build)
python3 scripts/check-docs.py
python3 -B scripts/test_release_macos.py
scripts/test-quicklook.sh
```

<a id="faq"></a>

## FAQ

**Como usar a Visualização Rápida?** Copie `target/release/bundle/macos/JSON Editor.app` para `/Applications` e abra o aplicativo uma vez. Selecione um JSON de até 10 MiB no Finder e pressione a barra de espaço. Arraste o arquivo para o ícone no Dock para editá-lo.

## Projeto e licença

[Como contribuir](../../CONTRIBUTING.md) · [Roadmap](../../ROADMAP.md) · [Changelog](../../CHANGELOG.md) · [Security](../../SECURITY.md) · [PL · Instrukcja](../../docs/GUIDE.pl.md) · [PL · Funkcje i testy](../../SPEC.md)

[MIT](../../LICENSE) © 2026 stelmach-systems · [SchemaStore](../../app/src-tauri/schemas/README.md) · [Apache-2.0](../../app/src-tauri/schemas/LICENSE)
