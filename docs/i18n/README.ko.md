![JSON Editor · macOS 15+ · Apple Silicon](../../docs/assets/banner.svg)

[English](../../README.md) · [Polski](../../docs/i18n/README.pl.md) · [Deutsch](../../docs/i18n/README.de.md) · [Español](../../docs/i18n/README.es.md) · [Italiano](../../docs/i18n/README.it.md) · [Français](../../docs/i18n/README.fr.md) · [Português](../../docs/i18n/README.pt-BR.md) · [Українська](../../docs/i18n/README.uk.md) · [日本語](../../docs/i18n/README.ja.md) · [简体中文](../../docs/i18n/README.zh-CN.md) · **한국어**

# JSON Editor

JSON Editor는 API 응답, 설정 파일, 내보낸 데이터를 Mac에서 로컬로 다루는 편집기입니다. 트리에서 값을 바꾸면 원문에서 바로 확인할 수 있습니다. Rust 인덱스가 원문의 위치를 기록하므로 주변 숫자의 표기, 키 순서, 중복 키가 그대로 유지됩니다.

**개발 미리보기 · 0.1.5**  ·  macOS 15+  ·  Apple Silicon  ·  [MIT](../../LICENSE)

**[Apple Silicon용 다운로드 · DMG](https://github.com/stelmach-systems/json-editor/releases/download/v0.1.5/JSON-Editor-0.1.5-arm64.dmg)** · [GitHub Releases](https://github.com/stelmach-systems/json-editor/releases)

DMG를 열고 JSON Editor를 응용 프로그램 폴더로 드래그하세요. About에서 업데이트를 확인하세요. Apple 공증을 받지 않아 macOS에서 실행이 차단될 수 있습니다.

[소스에서 실행](#start) · [사용 예시](#orbit) · [도구](#tools) · [대용량 파일](#size) · [단축키](#keys) · [개발](#dev) · [FAQ](#faq)

> GitHub에서 소스 코드로 제공합니다. 중요한 파일은 먼저 백업하세요. M4와 macOS 15에서의 검증은 아직 남아 있습니다. 앱은 영어와 폴란드어를 지원하며 밝은 모드, 어두운 모드, 시스템 설정 중에서 선택할 수 있습니다.

![텍스트와 트리에서 같은 필드를 선택한 모습](../../docs/assets/editor.svg)

<a id="start"></a>

## 소스에서 실행

Apple Silicon Mac과 macOS 15 이상이 필요합니다. 다음 도구를 설치하세요.

- Xcode Command Line Tools (`xcode-select --install`)
- [Rust](https://rustup.rs/) · stable
- [Node.js](https://nodejs.org/) 22.13+ · npm

```sh
git clone https://github.com/stelmach-systems/json-editor.git
cd json-editor/app
npm ci
npm run tauri dev
```

⌘O를 누르거나 파일을 창으로 끌어다 놓으세요. 훑어보기를 사용하려면 Xcode를 설치하고 Control‑C로 서버를 멈춘 뒤 `app/`에서 다음 명령을 실행하세요.

```sh
cd ..
scripts/bundle-macos.sh
```

<a id="orbit"></a>

## 사용 예시

1. [orbit.json](../../examples/orbit.json) 파일을 열고 `probes`를 펼치세요. 두 번째 객체가 Europa입니다.
2. ⌘P로 `$.probes[1].online`을 검색하세요. 트리가 펼쳐지고 원문에서 `false`가 강조됩니다.
3. 값을 `true`로 바꾼 뒤 `9007199254740993`과 `2.370`이 그대로인지 확인하세요. JSONPath, JSON Pointer, jq 또는 JavaScript 형식으로 경로를 복사할 수 있습니다.

![online 필드로 가는 세 가지 경로](../../docs/assets/paths.svg)

4. ⌘Z로 되돌리고 [orbit-next.json](../../examples/orbit-next.json) 파일을 연 다음 ⌘D로 두 탭을 선택하세요. **Data** 는 차이 한 건을 보여 주며 **Lines** 는 공백 차이도 표시합니다. 화살표로 변경 사항을 하나씩 적용할 수 있습니다.

![값 하나가 다른 두 파일 비교](../../docs/assets/compare.svg)

<a id="tools"></a>

## 도구

**편집** 필드를 이동하거나 복제하고 유형을 바꾸거나 특정 필드를 기준으로 배열을 정렬하세요. 복구 및 바꾸기 결과를 미리 보고 선택한 부분을 정렬하거나 압축할 수 있습니다.

**탐색** 트리를 필터링하고 책갈피를 추가한 뒤 `$.probes[*].name`을 검색해 보세요. JSONPath 문법 일부와 로컬 jq를 지원합니다. 표를 필터링하고 표시 순서대로 CSV로 내보낼 수 있습니다.

**검증** 로컬 JSON Schema, 내장 스키마 네 개 또는 SchemaStore에서 직접 내려받은 스키마를 사용하세요. 로컬 참조로 스키마 폴더와 하위 폴더의 JSON 파일을 열 수 있습니다. 예시로 TypeScript 타입과 Swift Codable 모델을 생성할 수 있습니다.

**형식** JSON, JSONC, JSON5, JSON Lines에 각각 다른 규칙을 적용합니다. YAML, TOML, XML은 텍스트를 편집하고 읽기 전용 트리로 확인합니다. 문자열 속 JSON, Unix 시간, Base64도 살펴볼 수 있습니다.

**기록** 탭, 디스크 파일, Git HEAD 또는 최대 100개 로컬 버전을 비교합니다. 복원한 버전은 ⌘S로 저장합니다. 데이터 비교는 차이를 페이지당 최대 200건까지 표시합니다.

입력 중에 초안이 저장됩니다. 초안이 손상되면 이전에 기기에 저장한 세션 사본에서 해당 탭을 복구합니다. 저장하기 전에 복구 알림과 복원된 내용을 확인하세요.

<a id="size"></a>

## 대용량 파일

20 MiB까지는 텍스트와 트리가 함께 열립니다. 20 MiB를 넘거나 10 MiB를 넘으면서 한 줄이 1 MiB보다 길면 트리 편집이 우선입니다. 1,000,000,000바이트를 넘으면 64 KiB 단위로만 읽을 수 있습니다. 아래 측정값은 파싱과 인덱싱만 포함합니다.

[jsonbench](../../scripts/bench-macos.sh) · Apple M5 · macOS 27.0.1 · 99 MiB · 5 333 331 nodes · 159.39 ms (Rust parser + index, n = 1)

수백만 행이 있는 트리에서는 필터 옆에서 펼칠 깊이를 선택하세요. 편집기는 512행마다 위치를 기록하고 스크롤할 때 화면에 표시할 행을 재구성합니다.

<a id="local"></a>

## 개인정보

계정이 필요 없으며 사용 통계를 보내지 않습니다. 초안과 기록에 원문 전체가 남을 수 있습니다. URL 가져오기나 스키마 다운로드를 요청하면 네트워크를 사용합니다. 수동으로 업데이트를 확인하면 GitHub의 `main` 브랜치와 버전 및 빌드 번호를 비교합니다. 설치 파일은 내려받지 않습니다.

<a id="keys"></a>

## 단축키

| 키 | 동작 |
| --- | --- |
| <kbd>⌘K</kbd> | 명령 팔레트 |
| <kbd>⌘P</kbd> | 경로 검색 |
| <kbd>⌘D</kbd> | 비교 |
| <kbd>⌘F / ⇧⌘H</kbd> | 찾기 및 바꾸기 |
| <kbd>⇧⌘F</kbd> | 서식 지정 |
| <kbd>⇧⌘I</kbd> | 값 확인 |
| <kbd>⇧⌘O</kbd> | 정리 |
| <kbd>⇧⌘B</kbd> | 책갈피 |
| <kbd>⌘[ / ⌘]</kbd> | 뒤로 및 앞으로 |
| <kbd>⇧⌘1 / ⇧⌘2</kbd> | 텍스트 및 트리 |

<a id="dev"></a>

## 개발

`app/`에서 `npm ci`를 실행한 다음 Xcode, Python 3, OpenSSL을 준비하고 프로젝트 루트에서 테스트하세요.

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

**훑어보기는 어떻게 사용하나요?** `target/release/bundle/macos/JSON Editor.app`을 `/Applications`에 복사하고 한 번 실행하세요. Finder에서 10 MiB 이하의 JSON 파일을 선택하고 스페이스 바를 누르세요. 편집하려면 파일을 Dock의 앱 아이콘으로 드래그하세요.

## 프로젝트 및 라이선스

[기여 방법](../../CONTRIBUTING.md) · [Roadmap](../../ROADMAP.md) · [Changelog](../../CHANGELOG.md) · [Security](../../SECURITY.md) · [PL · Instrukcja](../../docs/GUIDE.pl.md) · [PL · Funkcje i testy](../../SPEC.md)

[MIT](../../LICENSE) © 2026 stelmach-systems · [SchemaStore](../../app/src-tauri/schemas/README.md) · [Apache-2.0](../../app/src-tauri/schemas/LICENSE)
