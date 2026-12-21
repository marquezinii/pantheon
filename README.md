<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/brand/pantheon-logo-dark.png" />
  <img src="docs/brand/pantheon-logo.png" alt="Pantheon" height="72" />
</picture>

# Pantheon

### Sua equipe de engenharia feita de IAs, num app nativo em Rust.

</div>

O Pantheon junta vários modelos de IA numa **equipe de engenharia de software** que trabalha
como uma equipe humana. Você escolhe quem é o **chefe** da sessão (por exemplo, o Opus pela
assinatura do Claude Code) e dá uma tarefa no chat. A equipe planeja, divide o trabalho, debate
a arquitetura, executa em paralelo e entrega. O chefe responde pelo resultado: revisa tudo antes
de aprovar e manda de volta o que não estiver bom.

É um app desktop nativo (egui), um executável só: sem navegador, sem Docker, sem servidor.

## Quem pode entrar na equipe

| Provedor | Como conecta | Ferramentas |
|---|---|---|
| **Claude Code** (assinatura) | CLI oficial `claude`, com o seu login | as do próprio Claude Code |
| **Codex** (assinatura ChatGPT) | CLI oficial `codex`, com o seu login | as do próprio Codex |
| **Anthropic API** | chave de API | as do Pantheon |
| **DeepSeek, xAI Grok, Google Gemini, OpenAI** | chave de API (endpoint compatível com OpenAI) | as do Pantheon |
| **OpenRouter** (inclui modelos `:free`) | chave de API | as do Pantheon |
| **OpenCode Zen** (inclui modelos gratuitos) | chave de API | as do Pantheon |
| **Nous Research / Hermes**, **Groq** | chave de API | as do Pantheon |
| **Ollama** (local, gratuito) | `http://localhost:11434/v1` | as do Pantheon |
| **Qualquer endpoint compatível com OpenAI** | "Provedor personalizado" | as do Pantheon |

As chaves de API ficam no cofre do sistema (Gerenciador de Credenciais do Windows), nunca no
arquivo de configuração. Também dá para usar variáveis de ambiente (`DEEPSEEK_API_KEY`,
`OPENROUTER_API_KEY` etc.). O botão **Buscar modelos** lista os modelos que o provedor oferece
de verdade, e o filtro **só gratuitos** separa os `:free`.

As ferramentas do Pantheon (para membros de API) são: ler, escrever e editar arquivos; listar e
buscar no projeto; rodar comandos no terminal (PowerShell no Windows: `git`, `gh`, builds,
testes); baixar páginas da web; e mandar mensagens no canal da equipe. Os agentes de CLI usam as
ferramentas que já têm. Com o GitHub CLI (`gh`) logado, todos podem abrir PRs, ver issues etc.,
mas só quando você pedir.

## Como a equipe trabalha

1. **Plano.** O chefe lê o pedido (e o projeto, se precisar) e responde direto ou divide o
   trabalho em tarefas. Cada tarefa tem responsável, critérios de aceite e os arquivos que são
   dela.
2. **Debate** (quando a escolha não é óbvia). Os membros propõem abordagens e depois respondem
   às propostas uns dos outros. O chefe decide e planeja.
3. **Execução em paralelo.** Cada membro faz uma tarefa por vez. Tarefas que mexem nos mesmos
   arquivos nunca rodam juntas, e uma dependência só começa depois de entregue.
4. **Revisão do chefe.** O chefe confere diffs, roda builds e testes, aprova, devolve com
   feedback (para a mesma pessoa ou outra) ou cria tarefas novas. Os passos 3 e 4 se repetem
   até ele declarar pronto ou acabar o limite de rodadas. No fim vem o **relatório final**.

Você pode mandar mensagens enquanto a equipe trabalha. O chefe lê na revisão seguinte. O botão
**Parar** interrompe tudo, inclusive os processos das CLIs.

**Autonomia** (por sessão):
- *Total*: acesso livre ao computador, como você pediu. Os agentes de CLI rodam sem pedir
  permissão.
- *Restrita à pasta*: escritas só dentro da pasta do projeto. O Codex roda no sandbox
  `workspace-write` e o Claude Code em `acceptEdits`.
  Atenção: nos agentes de API, as ferramentas de arquivo respeitam a pasta (links simbólicos
  incluídos), mas `run_command` não é um sandbox; um comando de terminal ainda alcança o resto da máquina.
- No passo de planejamento o chefe roda só com leitura (Claude Code sem edição/terminal,
  Codex em `read-only`), em qualquer modo.

## Rodar

Pré-requisitos: Rust estável. Para as assinaturas, instale e faça login nas CLIs (`claude`,
`codex login`).

```powershell
cargo run --release -p pantheon            # o app
```

O executável fica em `target/release/pantheon.exe`, com o ícone do Pantheon.

### Sem janela

`pantheon-cli` usa a mesma configuração e salva a sessão, que depois aparece no app:

```powershell
cargo run --release -p pantheon --bin pantheon-cli -- members
cargo run --release -p pantheon --bin pantheon-cli -- run --workspace C:\Projects\meu-app --lead opus --members opus,codex "Façam uma rodada de caça a bugs"
```

## Onde ficam os dados

`%APPDATA%\Pantheon\Pantheon\data\` (`config.json` e `sessions\*.json`). A variável
`PANTHEON_HOME` troca a pasta.

## Estrutura

```
Cargo.toml           workspace (versão, edição e dependências compartilhadas)
crates/engine/       pantheon-engine: provedores, ferramentas, orquestração da equipe
  src/config.rs        provedores e membros (presets incluídos)
  src/secrets.rs       chaves no cofre do sistema
  src/llm/             clientes HTTP (compatível com OpenAI, Anthropic) com tool calling
  src/cli_agents.rs    Claude Code e Codex via CLI (stream JSON)
  src/tools.rs         arquivos, terminal, busca, web, canal da equipe
  src/agent.rs         roda um membro (loop de ferramentas para APIs)
  src/team.rs          plano → debate → execução paralela → revisão
  src/prompts.rs       o que cada papel recebe
crates/desktop/      pantheon: app egui + pantheon-cli
docs/brand/          logo, ícones e mascote (Guardian)
.github/             CI, release e Dependabot
```

## Desenvolvimento

```powershell
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

O teste `full_request_plans_debates_executes_and_reviews` cobre o fluxo inteiro com um backend
simulado. O CI (`.github/workflows/ci.yml`) roda os três comandos acima no Windows a cada push e
pull request. Uma tag `v*` (por exemplo `git tag v0.1.0 && git push origin v0.1.0`) dispara
`.github/workflows/release.yml`, que compila e publica `pantheon.exe` e `pantheon-cli.exe` numa
release do GitHub.

## Licença

Apache-2.0 (veja `LICENSE`). O Pantheon nasceu como derivado do
[Omnigent](https://github.com/omnigent-ai/omnigent); a atribuição original está em `NOTICE`.
