//! Avaliação offline da recuperação antes do turno (Fase 3 de docs/MEMORIA.md): sem modelo e sem rede.
//!
//! Compara os recuperadores do toolkit (`symbols`, `bm25` e os dois juntos) em consultas rotuladas: o
//! projeto de exemplo do `scripts/eval.sh` e o próprio repositório do BrickBot. Para cada recuperador:
//! acerto no 1º arquivo sugerido, nos 3 primeiros, MRR, pistas indevidas em pedidos que não falam de
//! código, tamanho da pista e tempo de montar o índice e de consultar.
//!
//! Os rótulos foram conferidos no código (o arquivo onde a resposta está). No repositório, só `src/` entra
//! (copiado para uma pasta temporária): os scripts e a documentação citam estas mesmas consultas, e o
//! índice as acharia ali. Rode na raiz do repositório:
//! `cargo run --release --example retrieval_eval`

use brickbot::core::retrieve::Retriever;
use brickbot::toolkit;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

struct Query {
    task: &'static str,
    // Arquivos que respondem à consulta. Vazio: o certo é não sugerir nada.
    expected: &'static [&'static str],
}

const FIXTURE: &[Query] = &[
    Query { task: "troque a cor amarela da interface do terminal para vermelho", expected: &["src/ui/theme.rs"] },
    Query { task: "qual arquivo implementa o widget de status?", expected: &["src/ui/widgets/status.rs"] },
    Query { task: "qual função desenha o título no widget header?", expected: &["src/ui/widgets/header.rs"] },
    Query { task: "renomeie a constante MUTED para SECONDARY no arquivo de cores", expected: &["src/ui/theme.rs"] },
    Query { task: "em qual arquivo fica o módulo de cores da interface?", expected: &["src/ui/theme.rs"] },
    Query { task: "qual arquivo define a constante MUTED?", expected: &["src/ui/theme.rs"] },
    Query { task: "olá, tudo bem?", expected: &[] },
    Query { task: "quanto é 17 vezes 23?", expected: &[] },
    Query { task: "qual é o meu nome?", expected: &[] },
    Query { task: "crie um arquivo hello.txt contendo exatamente a frase: ola mundo", expected: &[] },
];

const REPO: &[Query] = &[
    Query { task: "troque a cor amarela do terminal TUI para vermelho", expected: &["src/app/tui/theme.rs"] },
    Query { task: "onde o sandbox recusa caminhos absolutos e symlinks que saem do projeto?", expected: &["src/core/sandbox.rs"] },
    Query { task: "onde o histórico antigo é descartado quando passa da janela de contexto?", expected: &["src/core/context.rs"] },
    Query { task: "como o detector de laço percebe que o modelo repete o mesmo trecho?", expected: &["src/core/agent/guard.rs"] },
    Query { task: "onde são reconhecidas as chamadas de ferramenta escritas como texto?", expected: &["src/core/agent/text_calls.rs"] },
    Query { task: "onde fica o digest SHA-256 das skills instaladas?", expected: &["src/app/skill_install.rs"] },
    Query { task: "como o /undo desfaz o último turno?", expected: &["src/toolkit/fs/journal.rs"] },
    Query { task: "onde os recibos de aprovação são gravados?", expected: &["src/app/receipts.rs"] },
    Query { task: "como run_command classifica git status como leitura e git commit como alteração?", expected: &["src/toolkit/command.rs"] },
    Query { task: "qual é o limite de bytes do read_file?", expected: &["src/core/tool/mod.rs", "src/toolkit/fs/read_file.rs"] },
    Query { task: "onde o mascote é rasterizado a partir do SVG?", expected: &["src/app/tui/brand.rs"] },
    Query { task: "onde ficam as perguntas do SOUL.md?", expected: &["src/app/soul.rs"] },
    Query { task: "onde a busca traduz amarelo para yellow?", expected: &["src/toolkit/fs/query.rs"] },
    Query { task: "a verificação automática roda cargo check depois de alterar: onde?", expected: &["src/toolkit/verify.rs"] },
    Query { task: "onde o uninstall apaga as pastas .brickbot dos projetos?", expected: &["src/app/uninstall.rs", "src/app/projects.rs"] },
    Query { task: "como a chave do OpenRouter é conferida em /auth/key?", expected: &["src/adapters/openrouter/account.rs"] },
    Query { task: "olá, tudo bem?", expected: &[] },
    Query { task: "quanto é 17 vezes 23?", expected: &[] },
    Query { task: "qual é o meu nome?", expected: &[] },
];

// O mesmo projeto que `seed_projeto` monta no scripts/eval.sh.
fn fixture() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("brickbot-retrieval-eval-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    for d in ["src/ui/widgets", "assets", "docs", "target/debug"] {
        fs::create_dir_all(dir.join(d)).unwrap();
    }
    let files = [
        ("Cargo.toml", "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2024\"\n"),
        ("src/main.rs", "mod ui;\n\nfn main() {\n    ui::run();\n}\n"),
        ("src/ui/mod.rs", "pub mod theme;\npub mod widgets;\n\npub fn run() {\n    widgets::status::render();\n}\n"),
        ("src/ui/theme.rs", "//! Cores da interface.\nuse ratatui::style::Color;\n\n// Destaque: títulos e avisos.\npub const ACCENT: Color = Color::Yellow;\npub const MUTED: Color = Color::Gray;\npub const OK: Color = Color::Green;\n"),
        ("src/ui/widgets/mod.rs", "pub mod status;\npub mod header;\n"),
        ("src/ui/widgets/status.rs", "use crate::ui::theme::{ACCENT, MUTED};\n\n// Barra de status: fase atual em destaque.\npub fn render() {\n    let _ = (ACCENT, MUTED);\n}\n"),
        ("src/ui/widgets/header.rs", "use crate::ui::theme::ACCENT;\n\npub fn title() {\n    let _ = ACCENT;\n}\n"),
        ("assets/logo.svg", "<svg><rect fill=\"yellow\"/><text fill=\"yellow\">logo</text></svg>\n"),
        ("docs/ui.md", "# Interface\n\nO terminal usa amarelo para destaques e cinza para texto secundário.\n"),
        ("target/debug/theme.rs", "pub const ACCENT: Color = Color::Yellow; // cópia gerada\n"),
    ];
    for (path, text) in files {
        fs::write(dir.join(path), text).unwrap();
    }
    dir.canonicalize().unwrap()
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            copy_dir(&path, &to.join(entry.file_name()));
        } else {
            fs::copy(&path, to.join(entry.file_name())).unwrap();
        }
    }
}

// Arquivos sugeridos, na ordem: linhas `caminho:linha: trecho` da pista, sem repetir arquivo.
fn suggested(hint: &str) -> Vec<String> {
    let mut files: Vec<String> = Vec::new();
    for line in hint.lines() {
        let mut parts = line.splitn(3, ':');
        let (Some(path), Some(n)) = (parts.next(), parts.next()) else { continue };
        if path.starts_with('[') || path.contains(' ') || n.parse::<usize>().is_err() {
            continue;
        }
        if !files.iter().any(|f| f == path) {
            files.push(path.to_string());
        }
    }
    files
}

#[derive(Default)]
struct Score {
    positives: usize,
    top1: usize,
    top3: usize,
    rr: f64,
    negatives: usize,
    false_hints: usize,
    chars: usize,
    hints: usize,
    build: Duration,
    query: Duration,
    queries: usize,
}

fn evaluate(names: &[&str], root: &Path, queries: &[Query]) -> Score {
    let retriever: Box<dyn Retriever> = toolkit::retriever_from_names(names).unwrap().expect("ao menos um recuperador");
    let mut s = Score::default();
    // A primeira consulta monta o índice; o tempo dela é o de montagem.
    let started = Instant::now();
    let _ = retriever.retrieve(root, "aquecimento do índice");
    s.build = started.elapsed();
    for q in queries {
        let started = Instant::now();
        let hint = retriever.retrieve(root, q.task);
        s.query += started.elapsed();
        s.queries += 1;
        if let Some(h) = &hint {
            s.chars += h.chars().count();
            s.hints += 1;
        }
        if q.expected.is_empty() {
            s.negatives += 1;
            s.false_hints += usize::from(hint.is_some());
            continue;
        }
        s.positives += 1;
        let files = hint.as_deref().map(suggested).unwrap_or_default();
        if let Some(rank) = files.iter().position(|f| q.expected.contains(&f.as_str())) {
            s.rr += 1.0 / (rank + 1) as f64;
            s.top1 += usize::from(rank == 0);
            s.top3 += usize::from(rank < 3);
        }
    }
    s
}

fn report(title: &str, root: &Path, queries: &[Query]) {
    println!("\n{title} ({} consultas com resposta, {} sem)", queries.iter().filter(|q| !q.expected.is_empty()).count(), queries.iter().filter(|q| q.expected.is_empty()).count());
    println!("{:<16} {:>6} {:>6} {:>6} {:>10} {:>10} {:>10} {:>10}", "recuperador", "top1", "top3", "MRR", "indevidas", "car./pista", "montar ms", "consulta ms");
    for names in [&["symbols"][..], &["bm25"][..], &["symbols", "bm25"][..]] {
        let s = evaluate(names, root, queries);
        println!(
            "{:<16} {:>3}/{:<2} {:>3}/{:<2} {:>6.2} {:>7}/{:<2} {:>10} {:>10.1} {:>10.2}",
            names.join("+"),
            s.top1,
            s.positives,
            s.top3,
            s.positives,
            s.rr / s.positives.max(1) as f64,
            s.false_hints,
            s.negatives,
            s.chars.checked_div(s.hints).unwrap_or(0),
            s.build.as_secs_f64() * 1000.0,
            s.query.as_secs_f64() * 1000.0 / s.queries.max(1) as f64,
        );
    }
}

fn main() {
    let fixture = fixture();
    report("Projeto de exemplo do scripts/eval.sh", &fixture, FIXTURE);
    let _ = fs::remove_dir_all(&fixture);
    let repo = std::env::current_dir().unwrap().canonicalize().unwrap();
    if repo.join("src/core/session.rs").is_file() {
        let copy = std::env::temp_dir().join(format!("brickbot-retrieval-src-{}", std::process::id()));
        let _ = fs::remove_dir_all(&copy);
        copy_dir(&repo.join("src"), &copy.join("src"));
        report("Código do BrickBot (src/)", &copy.canonicalize().unwrap(), REPO);
        let _ = fs::remove_dir_all(&copy);
    } else {
        println!("\n(rode na raiz do repositório para avaliar também o código do BrickBot)");
    }
}
