//! Skills na sessão: o catálogo no prompt do sistema e as que o usuário cita numa tarefa.

use super::*;

impl Session {
    // Oferece skills ao modelo: o catálogo vai ao prompt do sistema e `load_skill` é registrada.
    // Sem skills, a sessão não muda.
    pub fn with_skills(mut self, skills: Vec<Skill>, disabled: Disabled) -> Self {
        if skills.is_empty() {
            return self;
        }
        self.registry = self.registry.with_tool(Box::new(skills::LoadSkill::new(skills.clone(), Arc::clone(&disabled))));
        self.all_skills = skills;
        self.disabled = disabled;
        self.apply_skills();
        self
    }

    // Reconstrói o prompt do sistema com o catálogo das skills ligadas, se a escolha mudou.
    pub(super) fn apply_skills(&mut self) {
        let off = skills::disabled_now(&self.disabled);
        if self.applied.as_ref() == Some(&off) {
            return;
        }
        let enabled: Vec<Skill> = self.all_skills.iter().filter(|s| !off.contains(&s.name)).cloned().collect();
        let catalog = skills::catalog(&enabled);
        let content = if catalog.is_empty() {
            self.base_system.clone()
        } else {
            format!("{}\n\n{catalog}", self.base_system)
        };
        if let Some(system) = self.messages.first_mut() {
            system["content"] = Value::String(content);
        }
        self.applied = Some(off);
    }

    // Anexa o corpo de cada skill ligada cujo nome aparece na tarefa. Não depende de o modelo chamar `load_skill`.
    // Devolve o texto e quantas skills foram anexadas.
    pub(super) fn with_named_skills(&self, input: &str) -> (String, usize) {
        let lower = input.to_lowercase();
        let mut text = input.to_string();
        let mut attached = 0;
        let off = skills::disabled_now(&self.disabled);
        for skill in self.all_skills.iter().filter(|s| !off.contains(&s.name)) {
            if lower.contains(&skill.name.to_lowercase()) {
                attached += 1;
                text.push_str(&format!("\n\n[Instruções da skill {}]\n{}", skill.name, skill.body));
                // O corpo cita os arquivos da skill como caminhos (references/x.md). Sem este aviso, um
                // modelo pequeno os procura no projeto com read_file, onde eles não estão.
                if !skill.files.is_empty() {
                    text.push_str(&format!(
                        "\n[Arquivos da skill {0}: {1}. Não estão no projeto: leia com load_skill, name \"{0}\" e file.]",
                        skill.name,
                        skill.files.join(", ")
                    ));
                }
            }
        }
        (text, attached)
    }
}
