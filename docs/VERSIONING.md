# Версионирование

Единый контракт: **SemVer 2.0.0** + [Keep a Changelog](https://keepachangelog.com/).

## Формат

```
MAJOR.MINOR.PATCH[-alpha.N|-beta.N|-rc.N]
```

| Компонент | Когда увеличивать |
|---|---|
| MAJOR | несовместимое изменение публичного API |
| MINOR | новая обратная совместимая возможность |
| PATCH | исправление, внутреннее изменение, документация, CI |
| `-alpha.N/-beta.N/-rc.N` | каждая итерация до стабильного релиза |

**Каждое обновление получает новую версию.** Не бывает коммита/релиза без
изменения версии. Пока framework в `2.0.0-alpha.N`, каждая итерация — `alpha.(N+1)`.

Kover-клиент версионируется независимо по тем же правилам.

## Источник истины

- `VERSION` — единственный ручной источник версии;
- `Cargo.toml [workspace.package].version` — синхронизируется скриптом;
- `CHANGELOG.md` — обязательная запись на версию;
- Android `version.properties` (`versionName`/`versionCode`) и iOS
  `MARKETING_VERSION`/`CURRENT_PROJECT_VERSION` — генерируются скриптом.

`versionCode` считается детерминированно:

```
major*10_000_000 + minor*100_000 + patch*1_000 + stage*100 + serial
stage: alpha=1, beta=2, rc=3, stable=9
```

## Команды

```bash
./scripts/version.sh show
./scripts/version.sh check
./scripts/version.sh bump prerelease "feat: ..."
./scripts/version.sh bump patch "fix: ..."
./scripts/version.sh bump minor "feat: ..."
./scripts/version.sh bump major "feat!: ..."
./scripts/version.sh release "2.0.0"
./scripts/version.sh tag
```

`bump` меняет `VERSION`, Cargo, changelog, Android/iOS, но не коммитит.
`tag` создаёт annotated `v<version>` и требует чистого дерева.

## Релизный цикл

1. Внести изменение.
2. `./scripts/version.sh bump … "краткое описание"`.
3. `cargo check --workspace` (обновит `Cargo.lock`).
4. `./scripts/version.sh check`.
5. Коммит `chore(release): <version>`.
6. `./scripts/version.sh tag`.
7. Push commit + tag.

CI обязан выполнять `./scripts/version.sh check`.
