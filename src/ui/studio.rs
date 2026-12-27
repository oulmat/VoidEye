//! A single contextual editor, not nine parallel renderer instances. Each change edits
//! only the selected draft; runtime persists per-design data by its stable key.
use super::*;

pub(super) const STUDIO: usize = 1;
pub(super) const OPEN_STUDIO: i32 = 220;
pub(super) const SECTION: i32 = 224;
pub(super) const POSE: i32 = 228;
pub(super) const MATERIAL: i32 = 232;
pub(super) const ACCENT: i32 = 233;
pub(super) const TINT_HEX: i32 = 234;
pub(super) const EYE_SELECTOR: i32 = 249;
pub(super) const COLLAPSE: i32 = 260;
pub(super) const PINNED_HEIGHT: i32 = 262;
const SWATCH: i32 = 255;
const SAMPLES: [MaterialMode; 3] = [
    MaterialMode::Ascii,
    MaterialMode::Braille,
    MaterialMode::Stripes,
];
pub(super) const TARGET: i32 = 235;
pub(super) const COPY: i32 = 236;
pub(super) const RESET_M: i32 = 237;
pub(super) const RESET_LOOK: i32 = 238;
const VARIANTS: i32 = 239;
pub(super) const REGION: i32 = 240;
const REGION_LABELS: [&str; 5] = ["Радужка", "Склера", "Веки", "Край зрачка", "Блики"];
const POSES: [(PreviewPose, &str); 4] = [
    (PreviewPose::Center, "АНФАС"),
    (PreviewPose::Side, "ПОВОРОТ"),
    (PreviewPose::Idle, "ПОКОЙ"),
    (PreviewPose::Stress, "СТРЕСС"),
];
pub(super) struct Studio {
    pub(super) pose: PreviewPose,
    pub(super) tint: String,
    pub(super) copy_key: Option<String>,
    pub(super) reset_confirm: i32,
    pub(super) reset_pending: Option<String>,
    pub(super) packs_open: bool,
    pub(super) geom_open: bool,
    pub(super) persp_open: bool,
    pub(super) clicks_open: bool,
    pub(super) reset_open: bool,
    accepted: Option<(String, u32)>,
}
impl Studio {
    pub(super) fn new(c: &Config) -> Self {
        Self {
            pose: PreviewPose::Center,
            tint: hex(c.material.tint),
            copy_key: None,
            reset_confirm: 0,
            reset_pending: None,
            packs_open: false,
            geom_open: true,
            persp_open: false,
            clicks_open: false,
            reset_open: false,
            accepted: None,
        }
    }
}
pub(super) fn nav_order(i: usize) -> i32 {
    i as i32
}
pub(super) fn nav_geometry(h: i32) -> (i32, i32, i32) {
    // 5 spacious terminal console destinations always fit cleanly above status footer.
    let top = if h < 500 { 96 } else { 102 };
    let step = ((h - top - 58) / NAV.len() as i32).clamp(28, 42);
    (top, step, (step - 5).max(22))
}
pub(super) fn value(i: usize, v: f32) -> String {
    match i {
        17 => format!("{v:.1} px"),
        20 | 26 | 27 => format!("{v:.0}°"),
        18 | 19 | 22 | 23 | 24 | 25 | 28 => format!("{:.0}%", 100. * v),
        21 | 29 => format!("{v:.2}×"),
        30 if v < 60. => lfmt!("{v:.0} s", "{v:.0} с"),
        30 => format!("{}:{:02}", v.round() as i32 / 60, v.round() as i32 % 60),
        _ => format!("{v:.2}"),
    }
}
// Logarithmic sleep slider gives the useful short delays more than a few pixels.
pub(super) fn slider_pos(i: usize, lo: f32, hi: f32, v: f32) -> f32 {
    if i == 30 {
        (v.clamp(lo, hi) / lo).ln() / (hi / lo).ln()
    } else {
        (v - lo) / (hi - lo)
    }
}
pub(super) fn slider_value(i: usize, lo: f32, hi: f32, t: f32) -> f32 {
    if i == 30 {
        (lo * (hi / lo).powf(t)).round().clamp(lo, hi)
    } else {
        lo + (hi - lo) * t
    }
}
impl Ui {
    fn active_pack(&self) -> Option<&EyePackInfo> {
        let id = self.draft.eye_pack.as_ref()?;
        self.packs.iter().find(|p| p.id.eq_ignore_ascii_case(id))
    }
    fn design_name(&self) -> &str {
        Design::selected(&self.draft)
            .map(|d| d.name)
            .or_else(|| self.active_pack().map(|p| p.name.as_str()))
            .or(self.draft.eye_pack.as_deref())
            .unwrap_or(tr("Глаз"))
    }
    fn supports_material(&self) -> bool {
        if Design::selected(&self.draft).is_some() {
            return true;
        }
        if let (Some(id), Some((accepted, abi))) =
            (self.draft.eye_pack.as_ref(), self.studio.accepted.as_ref())
        {
            if id.eq_ignore_ascii_case(accepted) {
                return *abi >= 2;
            }
        }
        self.active_pack().is_some_and(|p| p.material_abi >= 2)
    }
    /// Manifest scans describe what's on disk; a failed replacement may leave the
    /// previous shader bound. Only a successful runtime selection updates this tuple.
    pub fn set_active_material_abi(&mut self, pack_id: Option<&str>, abi: u32) {
        let id = pack_id.filter(|s| Design::from_id(s).is_none());
        let unchanged = match (&self.studio.accepted, id) {
            (None, None) => true,
            (Some((a, old)), Some(id)) => a.eq_ignore_ascii_case(id) && *old == abi,
            _ => false,
        };
        if unchanged {
            return;
        }
        let before = self.supports_material();
        self.studio.accepted = id.map(|s| (s.to_owned(), abi));
        if self.state.page.get() == STUDIO && before != self.supports_material() {
            self.request_preview();
            self.refresh_studio();
        }
    }
    pub(super) fn studio_link(&self) -> String {
        lfmt!("[ > ]  LOOK EDITOR  ::  {}", "[ > ]  РЕДАКТОР ОБРАЗА  ::  {}", self.design_name().to_uppercase())
    }
    pub(super) fn update_catalog_link(&self) {
        if let Some(h) = self.get(OPEN_STUDIO) {
            unsafe {
                put(h, &self.studio_link());
                redraw(h)
            }
        }
    }
    pub(super) fn copy_targets(&self) -> Vec<(String, String)> {
        let here = self.draft.design_key();
        let mut c = self.draft.clone();
        let mut v = vec![];
        for d in Design::ALL {
            c.preset = d.preset;
            c.eye_pack = d.id.map(str::to_owned);
            let key = c.design_key();
            if key != here {
                v.push((key, d.name.into()));
            }
        }
        for p in &self.packs {
            if p.material_abi < 2 || Design::from_id(&p.id).is_some() {
                continue;
            }
            c.eye_pack = Some(p.id.clone());
            let key = c.design_key();
            if key != here && !v.iter().any(|(s, _)| s == &key) {
                v.push((key, format!("{} · Eye Pack", p.name)));
            }
        }
        v
    }
    fn eye_choices(&self) -> Vec<(String, String, UiCommand)> {
        let mut c = self.draft.clone();
        let mut choices = Vec::new();
        for d in Design::ALL {
            c.eye_pack = d.id.map(str::to_owned);
            c.preset = d.preset;
            choices.push((
                c.design_key(),
                d.name.to_owned(),
                UiCommand::SelectDesign(d),
            ));
        }
        for p in &self.packs {
            if Design::from_id(&p.id).is_some() {
                continue;
            }
            c.eye_pack = Some(p.id.clone());
            choices.push((
                c.design_key(),
                format!("{} · Eye Pack", p.name),
                UiCommand::SelectEyePack(Some(p.id.clone())),
            ));
        }
        choices
    }
    pub(super) fn restore_studio_selection(&self) {
        if let Some(h) = self.get(EYE_SELECTOR) {
            let here = self.saved.design_key();
            if let Some(i) = self.eye_choices().iter().position(|(k, _, _)| *k == here) {
                unsafe {
                    send(h, CB_SETCURSEL, i, 0);
                }
            }
        }
    }
    pub(super) fn build_studio(&mut self) -> Result<(), String> {
        let supported = self.supports_material();
        let here = self.draft.design_key();
        let choices = self.eye_choices();
        let index = choices
            .iter()
            .position(|(k, _, _)| k == &here)
            .map_or(-1, |i| i as i32);
        // === STICKY/PINNED TOP DECK (never scrolls out of view!) ===
        unsafe {
            self.pinned_label(700 + EYE_SELECTOR, tr("ОБРАЗ"), 0, 11, 6)?;
            let h_sel = self.field_in(
                self.pinned,
                EYE_SELECTOR,
                w!("COMBOBOX"),
                "",
                (CBS_DROPDOWNLIST | CBS_HASSTRINGS | CBS_OWNERDRAWFIXED) as u32 | WS_VSCROLL.0,
                true,
                12,
                64,
                6,
                180,
                true,
            )?;
            for (_, n, _) in &choices {
                let v = wide(n);
                send(h_sel, CB_ADDSTRING, 0, v.as_ptr() as isize);
            }
            if !choices.is_empty() {
                send(h_sel, CB_SETCURSEL, index as usize, 0);
            }
            self.field_in(
                self.pinned,
                RESET_LOOK,
                w!("BUTTON"),
                self.reset_text(RESET_LOOK),
                BS_OWNERDRAW as u32,
                true,
                66,
                100,
                5,
                29,
                true,
            )?;
            self.field_in(
                self.pinned,
                PREVIEW,
                w!("STATIC"),
                tr("Кадр выбранного глаза"),
                0x000D,
                false,
                0,
                100,
                40,
                148,
                true,
            )?;
            for (i, (_, s)) in POSES.iter().enumerate() {
                let l = i as i32 * 25;
                self.field_in(
                    self.pinned,
                    POSE + i as i32,
                    w!("BUTTON"),
                    tr(s),
                    BS_OWNERDRAW as u32,
                    true,
                    l,
                    l + 24,
                    193,
                    28,
                    true,
                )?;
            }
            for (i, s) in [tr("ОПТИКА"), tr("ФАКТУРА"), tr("ДВИЖЕНИЕ"), tr("ПЕРЕНОС")]
                .iter()
                .enumerate()
            {
                let l = i as i32 * 25;
                self.field_in(
                    self.pinned,
                    SECTION + i as i32,
                    w!("BUTTON"),
                    s,
                    BS_OWNERDRAW as u32,
                    true,
                    l,
                    l + 24,
                    226,
                    30,
                    true,
                )?;
            }
        }
        // === SCROLLABLE BODY BELOW PINNED DECK ===
        match self.state.studio_section.get() {
            0 => {
                // ОПТИКА
                self.group(tr("-- 01 // ОПТИКА И ГЕОМЕТРИЯ ----------------"), 6)?;
                let hex_lbl = if self.hex_input != hex(self.saved.color) {
                    tr("Цвет · HEX *")
                } else {
                    tr("Цвет · HEX")
                };
                self.edit(HEX, hex_lbl, &self.hex_input.clone(), 36, false)?;
                let mut y = 72;
                for i in [0, 1, 2, 3] {
                    self.range(i, y)?;
                    y += 35;
                }
                self.label(
                    252,
                    tr("Изменения цвета и масштаба сразу видны в превью выше."),
                    0,
                    100,
                    y + 6,
                )?;
                self.form.extent = y + 40;
            }
            1 => {
                // ФАКТУРА
                let mode = if supported {
                    self.draft.material.mode.name()
                } else {
                    "v1 LOCKED"
                };
                self.group(
                    &lfmt!("-- 01 // TEXTURE  ::  {} ----------------", "-- 01 // ФАКТУРА  ::  {} ----------------", mode.to_uppercase()),
                    6,
                )?;
                if !supported {
                    self.label(
                        3410,
                        tr("[v1 LOCKED]  Eye Pack v1 — только авторский шейдер."),
                        0,
                        100,
                        38,
                    )?;
                    self.label(
                        252,
                        tr("Этот пакет не поддерживает замену материала / фактуры."),
                        0,
                        100,
                        70,
                    )?;
                    self.button(VARIANTS, tr("[ ПРОФИЛИ И ПАКЕТЫ ]"), 0, 100, 108)?;
                    self.form.extent = 152;
                    return Ok(());
                }
                let modes = MaterialMode::ALL.map(|m| m.name().to_owned());
                self.combo(
                    MATERIAL,
                    if self.draft.material.mode != self.saved.material.mode {
                        tr("Рисунок *")
                    } else {
                        tr("Рисунок")
                    },
                    &modes,
                    self.draft.material.mode as i32,
                    36,
                )?;
                let mut accents = modes;
                accents[0] = tr("Без акцента").into();
                self.combo(
                    ACCENT,
                    if self.draft.material.accent != self.saved.material.accent {
                        tr("Второй слой *")
                    } else {
                        tr("Второй слой")
                    },
                    &accents,
                    self.draft.material.accent as i32,
                    72,
                )?;
                if self.draft.material.mode == MaterialMode::Native
                    && self.draft.material.accent == MaterialMode::Native
                {
                    self.label(
                        252,
                        tr("Выберите фактуру или быструю пробу поверх авторской графики."),
                        0,
                        100,
                        112,
                    )?;
                    self.group(tr("-- БЫСТРЫЕ ПРОБЫ ----------------------------"), 148)?;
                    for (i, mode) in SAMPLES.into_iter().enumerate() {
                        let l = i as i32 * 34;
                        self.button(SWATCH + i as i32, mode.name(), l, l + 32, 180)?;
                    }
                    self.form.extent = 224;
                    return Ok(());
                }
                let mut y = 114;
                self.button(
                    COLLAPSE + 1,
                    if self.studio.geom_open {
                        tr("[▾]  ГЕОМЕТРИЯ УЗОРА (сетка, плотность, угол)")
                    } else {
                        tr("[▸]  ГЕОМЕТРИЯ УЗОРА (сетка, плотность, угол)")
                    },
                    0,
                    100,
                    y,
                )?;
                y += 38;
                if self.studio.geom_open {
                    for i in [17, 18, 19, 20, 21, 22] {
                        self.range(i, y)?;
                        y += 34;
                    }
                    self.check(9, y, 0, 100)?;
                    y += 36;
                }
                self.group(tr("-- ТОН И АНИМАЦИЯ УЗОРА ---------------------"), y)?;
                y += 32;
                let tint_lbl = if self.studio.tint != hex(self.saved.material.tint) {
                    tr("Оттенок · HEX *")
                } else {
                    tr("Оттенок · HEX")
                };
                self.edit(TINT_HEX, tint_lbl, &self.studio.tint.clone(), y, false)?;
                y += 36;
                for i in [23, 24] {
                    self.range(i, y)?;
                    y += 34;
                }
                self.group(tr("-- ОБЛАСТИ НАНЕСЕНИЯ ------------------------"), y)?;
                y += 32;
                for (i, s) in REGION_LABELS.iter().enumerate() {
                    let l = (i % 2) as i32 * 50;
                    unsafe {
                        let h = self.field(
                            REGION + i as i32,
                            w!("BUTTON"),
                            tr(s),
                            BS_AUTOCHECKBOX as u32,
                            true,
                            l,
                            l + 50,
                            y + (i / 2) as i32 * 30,
                            27,
                        )?;
                        send(
                            h,
                            BM_SETCHECK,
                            usize::from(self.draft.material.regions & (1 << i) != 0),
                            0,
                        );
                    }
                }
                self.form.extent = y + 104;
            }
            2 => {
                // ДВИЖЕНИЕ (кинематика + сигнал + раскрываемые Перспектива/Покой и Клики)
                self.group(tr("-- 01 // КИНЕМАТИКА И СИГНАЛ ----------------"), 6)?;
                let mut y = 36;
                for i in [4, 5, 6, 7, 8, 9, 10] {
                    self.range(i, y)?;
                    y += 33;
                }
                for (i, l, r, row_y) in [
                    (0, 0, 50, y),
                    (2, 50, 100, y),
                    (3, 0, 50, y + 30),
                    (4, 50, 100, y + 30),
                    (5, 0, 50, y + 60),
                    (1, 50, 100, y + 60),
                ] {
                    self.check(i, row_y, l, r)?;
                }
                y += 96;
                if self.draft.preset == Preset::Original && self.draft.eye_pack.is_none() {
                    self.check(11, y, 0, 100)?;
                    y += 32;
                }
                self.button(
                    COLLAPSE + 2,
                    if self.studio.persp_open {
                        tr("[▾]  ПЕРСПЕКТИВА, ЖИВОЙ ПОКОЙ И СОН")
                    } else {
                        tr("[▸]  ПЕРСПЕКТИВА, ЖИВОЙ ПОКОЙ И СОН")
                    },
                    0,
                    100,
                    y,
                )?;
                y += 38;
                if self.studio.persp_open {
                    if supported {
                        for i in 25..=27 {
                            self.range(i, y)?;
                            y += 33;
                        }
                    } else {
                        self.label(252, tr("[v1 LOCKED]  Геометрия задана пакетом."), 0, 100, y)?;
                        y += 30;
                    }
                    self.check(10, y, 0, 100)?;
                    y += 30;
                    if self.draft.idle_life {
                        for i in [28, 29] {
                            self.range(i, y)?;
                            y += 33;
                        }
                    }
                    if self.draft.sleep_enabled {
                        self.range(30, y)?;
                        y += 34;
                    }
                }
                self.button(
                    COLLAPSE + 3,
                    if self.studio.clicks_open {
                        tr("[▾]  РЕАКЦИЯ НА КЛИКИ (сила, дрожь, сброс)")
                    } else {
                        tr("[▸]  РЕАКЦИЯ НА КЛИКИ (сила, дрожь, сброс)")
                    },
                    0,
                    100,
                    y,
                )?;
                y += 38;
                if self.studio.clicks_open {
                    self.check(8, y, 0, 100)?;
                    y += 32;
                    for i in 12..17 {
                        self.range(i, y)?;
                        y += 33;
                    }
                }
                self.form.extent = y + 16;
            }
            _ => {
                // ПЕРЕНОС И СБРОС
                self.group(tr("-- 01 // ПЕРЕНОС ФАКТУРЫ И ПРОФИЛИ ----------"), 6)?;
                self.button(VARIANTS, tr("[ > ]  ОТКРЫТЬ ПРОФИЛИ И EYE PACKS"), 0, 100, 38)?;
                let mut y = 82;
                if supported {
                    let targets = self.copy_targets();
                    if !targets.is_empty() {
                        let selected = targets
                            .iter()
                            .position(|(k, _)| Some(k) == self.studio.copy_key.as_ref())
                            .unwrap_or(0);
                        self.studio.copy_key = Some(targets[selected].0.clone());
                        self.combo(
                            TARGET,
                            tr("Куда перенести"),
                            &targets.into_iter().map(|(_, n)| n).collect::<Vec<_>>(),
                            selected as i32,
                            y,
                        )?;
                        y += 38;
                        self.button(COPY, tr("[ СКОПИРОВАТЬ ТОЛЬКО ФАКТУРУ ]"), 0, 100, y)?;
                        y += 44;
                    }
                }
                self.group(tr("-- 02 // ВОССТАНОВЛЕНИЕ ОБРАЗА --------------"), y)?;
                y += 32;
                if supported {
                    self.button(RESET_M, self.reset_text(RESET_M), 0, 100, y)?;
                    y += 37;
                }
                self.label(
                    252,
                    tr("Кнопка сброса в закреплённой шапке сбрасывает только текущий образ."),
                    0,
                    100,
                    y,
                )?;
                self.form.extent = y + 40;
            }
        }
        Ok(())
    }
    pub(super) fn reset_text(&self, id: i32) -> &'static str {
        if self.studio.reset_confirm == id {
            tr("[ ! ] ПОДТВЕРДИТЬ")
        } else if id == RESET_M {
            tr("[ СБРОСИТЬ ФАКТУРУ ]")
        } else {
            tr("[ СБРОСИТЬ ОБРАЗ ]")
        }
    }
    pub(super) fn cancel_look_reset(&mut self) {
        if self.studio.reset_confirm != 0 {
            self.studio.reset_confirm = 0;
            self.repaint_reset_buttons();
        }
    }
    fn repaint_reset_buttons(&self) {
        for b in [RESET_M, RESET_LOOK] {
            if let Some(h) = self.get(b) {
                unsafe {
                    put(h, self.reset_text(b));
                    redraw(h);
                }
            }
        }
    }
    fn confirm_look_reset(&mut self) {
        if self.studio.reset_confirm != RESET_LOOK {
            self.studio.reset_confirm = RESET_LOOK;
            self.status(tr("Ещё раз: только настройки выбранного глаза."));
        } else {
            self.studio.reset_confirm = 0;
            // Reset the local per-eye draft with the exact same defaults as the
            // runtime. Do NOT Apply unrelated drafts (FPS, monitors, autostart).
            // Preserve their values/invalid text through the reset acknowledgement.
            crate::config::reset_look(&mut self.draft);
            self.hex_input = hex(self.draft.color);
            self.studio.tint = hex(self.draft.material.tint);
            self.studio.reset_pending = Some(self.draft.design_key());
            self.commands.push(UiCommand::ResetCurrentLook);
            self.status(tr("Восстановление исходного образа…"));
            self.request_preview();
        }
        self.repaint_reset_buttons();
    }
    fn refresh_studio(&mut self) {
        if let Err(e) = self.rebuild() {
            self.status(&e);
        }
    }
    pub(super) unsafe fn studio_command(&mut self, id: i32, code: u16, h: HWND) -> bool {
        if id == OPEN_STUDIO && code == 0 {
            self.go(STUDIO);
            return true;
        }
        // One implementation used by Catalog, Optics and the Workshop.
        if id == RESET_LOOK && code == 0 {
            self.confirm_look_reset();
            return true;
        }
        if self.state.page.get() != STUDIO {
            return false;
        }
        if (POSE..POSE + 4).contains(&id) && code == 0 {
            let i = (id - POSE) as usize;
            if self.studio.pose != POSES[i].0 {
                self.studio.pose = POSES[i].0;
                self.state.preview_pose.set(i);
                for j in 0..4 {
                    if let Some(b) = self.get(POSE + j) {
                        redraw(b);
                    }
                }
                self.state.preview.replace(preview::Preview::Waiting);
                if let Some(h) = self.get(PREVIEW) {
                    redraw(h);
                }
                self.request_preview();
            }
            return true;
        }
        if (SECTION..SECTION + 4).contains(&id) && code == 0 {
            let i = (id - SECTION) as usize;
            if self.state.studio_section.replace(i) != i {
                self.studio.reset_confirm = 0;
                self.form.scroll = 0;
                self.refresh_studio();
            }
            return true;
        }
        if (SWATCH..SWATCH + SAMPLES.len() as i32).contains(&id) && code == 0 {
            self.draft.material.mode = SAMPLES[(id - SWATCH) as usize];
            self.dirty();
            self.refresh_studio();
            return true;
        }
        if id == EYE_SELECTOR && code as u32 == CBN_SELCHANGE {
            let i = send(h, CB_GETCURSEL, 0, 0) as usize;
            if let Some((key, _, cmd)) = self.eye_choices().into_iter().nth(i) {
                if key != self.draft.design_key() {
                    self.cancel_look_reset();
                    if self.state.dirty.get() && !self.apply() {
                        self.restore_studio_selection();
                    } else {
                        self.commands.push(cmd);
                    }
                }
            }
            return true;
        }
        if id == TINT_HEX && code as u32 == EN_CHANGE {
            let s = get_text(h);
            if self.studio.tint != s {
                self.studio.tint = s;
                self.dirty();
            }
            return true;
        }
        if (id == MATERIAL || id == ACCENT) && code as u32 == CBN_SELCHANGE {
            if let Some(mode) = MaterialMode::ALL.get(send(h, CB_GETCURSEL, 0, 0) as usize) {
                if id == MATERIAL {
                    self.draft.material.mode = *mode;
                } else {
                    self.draft.material.accent = *mode;
                }
                if self.draft.material.mode == MaterialMode::Native
                    && self.draft.material.accent == MaterialMode::Native
                    && read_hex(&self.studio.tint).is_none()
                {
                    self.studio.tint = hex(self.draft.material.tint);
                }
                self.dirty();
                if id == MATERIAL || self.draft.material.mode == MaterialMode::Native {
                    self.refresh_studio();
                }
            }
            return true;
        }
        if id == TARGET && code as u32 == CBN_SELCHANGE {
            self.studio.copy_key = self
                .copy_targets()
                .get(send(h, CB_GETCURSEL, 0, 0) as usize)
                .map(|x| x.0.clone());
            return true;
        }
        if code != 0 {
            return false;
        }
        if (REGION..REGION + 5).contains(&id) {
            let bit = 1 << (id - REGION);
            if send(h, BM_GETCHECK, 0, 0) == 1 {
                self.draft.material.regions |= bit;
            } else {
                self.draft.material.regions &= !bit;
            }
            self.dirty();
            return true;
        }
        if id == FEATURE + 10 || id == FEATURE + 1 {
            *toggle(&mut self.draft, (id - FEATURE) as usize) = send(h, BM_GETCHECK, 0, 0) == 1;
            self.dirty();
            self.refresh_studio();
            return true;
        }
        if id == VARIANTS {
            self.go(PROFILES);
            return true;
        }
        if id == COPY {
            if let Some(key) = self.studio.copy_key.clone() {
                if self.copy_targets().iter().any(|(k, _)| *k == key)
                    && (!self.state.dirty.get() || self.apply())
                {
                    self.commands.push(UiCommand::CopyMaterialTo(key));
                }
            }
            return true;
        }
        if id == RESET_M {
            if self.studio.reset_confirm == id {
                self.studio.reset_confirm = 0;
                // Reset must work even when an unfinished tint field is invalid. The
                // runtime owns defaults; flush unrelated draft values before its reset.
                if self.state.dirty.get() {
                    self.studio.tint = hex(self.saved.material.tint);
                    self.draft.material = self.saved.material.clone();
                    if !self.apply() {
                        return true;
                    }
                }
                self.commands.push(UiCommand::ResetMaterial);
            } else {
                self.studio.reset_confirm = id;
                self.status(tr("Ещё раз для подтверждения. Другие образы не изменятся."));
            }
            self.repaint_reset_buttons();
            return true;
        }
        false
    }
}
