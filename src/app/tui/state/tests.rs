use super::*;
use crate::app::tui::tests::settings;
use brickbot::skills::Skill;

// Estado de teste: sem terminal, sem threads. Tudo o que estes testes exercitam é o modelo.
fn state() -> AppState {
    AppState::new(settings(false), brand::opening_mood(), mpsc::channel().1)
}

#[test]
fn a_slash_lists_the_commands_that_start_with_it() {
    let mut st = state();
    st.editor.insert_str("/mod");
    let menu = st.menu_matches();
    assert!(!menu.is_empty(), "um comando começa com /mod");
    assert!(menu.iter().all(|c| c.starts_with("/mod")), "só os que começam com /mod");
}

#[test]
fn plain_text_opens_no_menu() {
    let mut st = state();
    st.editor.insert_str("liste os arquivos");
    assert!(st.menu_matches().is_empty());
}

#[test]
fn no_menu_while_a_turn_is_running() {
    // Com o agente trabalhando, `/` no editor é só texto: o menu não aparece.
    let mut st = state();
    st.editor.insert_str("/model");
    st.work = Some(Work::new("pensando"));
    assert!(st.menu_matches().is_empty());
}

// --- roteiros de teclas: uma sequência de teclas e o que o estado guarda no fim ---

fn key(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::NONE)
}

fn ctrl(code: KeyCode) -> KeyEvent {
    KeyEvent::new(code, KeyModifiers::CONTROL)
}

// Um turno com uma decisão pendente. `batchable` diz se `a` pode aprovar o resto do turno.
fn pending(batchable: bool) -> (AppState, std::sync::mpsc::Receiver<bool>) {
    let mut st = state();
    let (tx, rx) = std::sync::mpsc::channel();
    let mut w = Work::new("executando create_file a.txt");
    w.approval = Some(tx);
    w.approval_batchable = batchable;
    st.work = Some(w);
    (st, rx)
}

#[test]
fn approving_with_s_sends_yes_and_clears_the_decision() {
    let (mut st, rx) = pending(true);
    assert_eq!(st.approval_key(key(KeyCode::Char('s'))), Decision::Replied);
    assert_eq!(rx.try_recv(), Ok(true));
    assert!(st.work.as_ref().unwrap().approval.is_none());
}

#[test]
fn other_keys_keep_the_decision_pending() {
    let (mut st, rx) = pending(true);
    assert_eq!(st.approval_key(key(KeyCode::Char('x'))), Decision::Held);
    assert!(st.work.as_ref().unwrap().approval.is_some(), "a decisão continua pendente");
    assert!(rx.try_recv().is_err(), "nada foi enviado");
    assert_eq!(st.approval_key(key(KeyCode::Char('n'))), Decision::Replied);
    assert_eq!(rx.try_recv(), Ok(false));
}

#[test]
fn a_approves_the_rest_of_the_turn_only_when_allowed() {
    let (mut st, rx) = pending(true);
    assert_eq!(st.approval_key(key(KeyCode::Char('a'))), Decision::Replied);
    assert_eq!(rx.try_recv(), Ok(true));
    assert!(st.work.as_ref().unwrap().approve_all, "as próximas edições passam");

    let (mut st, rx) = pending(false);
    assert_eq!(st.approval_key(key(KeyCode::Char('a'))), Decision::Held, "script e remoção não entram no lote");
    assert!(rx.try_recv().is_err());
    assert!(!st.work.as_ref().unwrap().approve_all);
}

#[test]
fn ctrl_c_refuses_and_asks_the_turn_to_cancel() {
    let (mut st, rx) = pending(true);
    assert_eq!(st.approval_key(ctrl(KeyCode::Char('c'))), Decision::Cancelled);
    assert_eq!(rx.try_recv(), Ok(false));
    assert!(st.work.as_ref().unwrap().cancelling);
}

#[test]
fn without_a_decision_the_key_is_not_consumed() {
    let mut st = state();
    assert_eq!(st.approval_key(key(KeyCode::Char('s'))), Decision::Pass);
}

#[test]
fn the_picker_filters_as_you_type_and_closes_on_escape() {
    let mut st = state();
    st.picker = Some(Picker { query: String::new(), index: 0, by_name: false });
    for c in "rev".chars() {
        assert!(!st.picker_key(key(KeyCode::Char(c))).unwrap());
    }
    assert_eq!(st.picker.as_ref().unwrap().query, "rev");
    st.picker_key(key(KeyCode::Backspace)).unwrap();
    assert_eq!(st.picker.as_ref().unwrap().query, "re");
    st.picker_key(key(KeyCode::Esc)).unwrap();
    assert!(st.picker.is_none());
}

#[test]
fn space_switches_the_selected_skill_off_and_back_on() {
    let mut st = state();
    st.settings.skills = vec![Skill { name: "revisar".into(), description: String::new(), dir: Default::default(), body: String::new(), files: vec![], builtin: false }];
    st.picker = Some(Picker { query: String::new(), index: 0, by_name: false });
    st.picker_key(key(KeyCode::Char(' '))).unwrap();
    assert!(st.settings.skills_off.lock().unwrap().contains("revisar"));
    st.picker_key(key(KeyCode::Char(' '))).unwrap();
    assert!(!st.settings.skills_off.lock().unwrap().contains("revisar"));
}

fn line_text(line: &Line<'_>) -> String {
    line.spans.iter().map(|s| s.content.as_ref()).collect()
}

#[test]
fn page_up_reads_older_lines_and_ctrl_end_goes_back_to_the_end() {
    let mut st = state();
    st.chat_area = Rect::new(0, 0, 40, 10);
    let lines: Vec<Line<'static>> = (0..80).map(|n| Line::from(format!("linha {n:02}"))).collect();
    st.transcript.push(lines);
    st.transcript.layout(40);
    st.transcript.scroll_to_end();
    let at_end = line_text(&st.transcript.visible(10)[0]);

    assert!(st.scroll_key(key(KeyCode::PageUp)));
    let up = line_text(&st.transcript.visible(10)[0]);
    assert_ne!(up, at_end, "PageUp mostra linhas mais antigas");

    assert!(st.scroll_key(ctrl(KeyCode::End)));
    assert_eq!(line_text(&st.transcript.visible(10)[0]), at_end, "Ctrl+End volta ao fim");
}

#[test]
fn keys_that_are_not_scroll_keys_pass_through() {
    let mut st = state();
    assert!(!st.scroll_key(key(KeyCode::Char('a'))));
}

#[test]
fn escape_closes_the_palette_without_running_anything() {
    let mut st = state();
    st.palette = Some(CommandPalette::new());
    assert_eq!(st.palette_input(key(KeyCode::Esc)), PaletteEffect::None);
    assert!(st.palette.is_none());
}

#[test]
fn enter_on_a_filtered_command_asks_to_run_it_and_closes() {
    let mut st = state();
    st.palette = Some(CommandPalette::new());
    for c in "model".chars() {
        assert_eq!(st.palette_input(key(KeyCode::Char(c))), PaletteEffect::None);
    }
    let effect = st.palette_input(key(KeyCode::Enter));
    assert!(matches!(effect, PaletteEffect::Submit(name) if name.contains("model")), "{effect:?}");
    assert!(st.palette.is_none(), "a paleta fecha ao escolher");
}

#[test]
fn the_outbox_holds_cancel_and_commands_for_the_runtime() {
    // O estado não fala com o worker: ele enfileira. A `App` entrega (cancelamento primeiro).
    let mut st = state();
    st.set_cancel(false);
    st.send(Command::Clear);
    assert_eq!(st.outbox.cancel, Some(false));
    assert!(matches!(st.outbox.commands.as_slice(), [Command::Clear]));
}

#[test]
fn fetch_with_a_url_asks_the_model_to_use_the_tool_and_starts_a_turn() {
    let mut st = state();
    st.submit("/fetch https://exemplo.com/a").unwrap();
    let sent = st.outbox.commands.iter().find_map(|c| match c {
        Command::Submit(text) => Some(text.clone()),
        _ => None,
    });
    let sent = sent.expect("a tarefa foi enviada ao worker");
    assert!(sent.contains("fetch") && sent.contains("https://exemplo.com/a"), "{sent}");
    assert!(st.work.is_some(), "o turno começou");
}

#[test]
fn fetch_without_a_url_prints_the_usage_and_sends_nothing() {
    let mut st = state();
    st.submit("/fetch").unwrap();
    assert!(st.outbox.commands.is_empty());
    assert!(st.work.is_none());
}
