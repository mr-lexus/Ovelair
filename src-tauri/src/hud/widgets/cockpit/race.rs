use super::*;

// The two 158 px side columns flank a fixed 160 px driving display.
impl Content<'_> {
    pub(super) fn race_sidebar(&self, p: &mut Painter) -> Result<()> {
        match self.key {
            "dash-duel" => self.duel(p),
            "dash-thermal" => self.thermal(p),
            _ => self.stint(p),
        }
    }

    fn duel(&self, p: &mut Painter) -> Result<()> {
        p.rounded(12., 12., 158., 190., 6., 0x0d1b2b);
        for (y, label, key, color) in [
            (16., "Газ", "throttle", GREEN),
            (62., "Тормоз", "brake", RED),
            (108., "Сцепление", "clutch", WARN),
            (154., "Руль", "steering", self.accent),
        ] {
            let input = self.num(key);
            let value = input.map_or("—".into(), |v| format!("{:.0}%", v.abs() * 100.));
            p.text(self.tr(label), 21., y, 80., 25., 14., DIM, true, false)?;
            p.right(&value, 99., y, 62., 25., 21., WHITE, true)?;
            if key == "steering" {
                p.rect(21., y + 29., 140., 8., RAIL);
                if let Some(v) = input {
                    let end = 70. * v.clamp(-1., 1.) as f32;
                    p.rect(91. + end.min(0.), y + 29., end.abs(), 8., color);
                }
                p.rect(90., y + 26., 2., 14., WHITE);
            } else {
                p.rev_strip(21., y + 27., 140., 12., 20, input.unwrap_or(0.), color, RAIL);
            }
        }
        Ok(())
    }

    fn stint(&self, p: &mut Painter) -> Result<()> {
        let axle = |i: usize| {
            if self.is_ac() {
                let peak = self.s()["ac"]["peakBrakeC"][i].as_f64()
                    .into_iter().chain(self.s()["ac"]["peakBrakeC"][i + 1].as_f64()).reduce(f64::max);
                return format!("{}{}", self.temperature(peak), self.temp_unit());
            }
            let discs = &self.s()["discMm"];
            let min = discs[i].as_f64().zip(discs[i + 1].as_f64()).map(|(a, b)| a.min(b));
            format!("{} {}", self.fmt(min, 1), self.tr("мм"))
        };
        let (label, value) = self.temperature_readout();
        let (front, rear) = if self.is_ac() {
            ("Передние диски · пик", "Задние диски · пик")
        } else {
            ("Передние диски · мин.", "Задние диски · мин.")
        };
        for (y, label, value, bg, ink) in [
            (12., label, value, self.accent, contrast(self.accent)),
            (76., front, axle(0), 0x241d19, WHITE),
            (140., rear, axle(2), 0x241d19, WHITE),
        ] {
            p.rounded(346., y, 158., 62., 5., bg);
            p.text(&self.tr(label).to_uppercase(), 347., y + 2., 156., 18., 11., ink, true, true)?;
            p.text(&value, 347., y + 18., 156., 40., 35., ink, true, true)?;
        }
        Ok(())
    }

    fn thermal(&self, p: &mut Painter) -> Result<()> {
        p.rounded(12., 12., 158., 190., 5., 0x152122);
        let title = format!(
            "{} · {}",
            self.tr("Тормоза").to_uppercase(),
            self.temp_unit()
        );
        p.text(&title, 12., 13., 158., 19., 13., self.accent, true, true)?;
        p.rect(90., 53., 2., 43., DIM);
        for y in [53., 96.] {
            p.rect(79., y - 1., 24., 2., DIM);
        }
        for (i, wheel) in ["ЛП", "ПП", "ЛЗ", "ПЗ"].iter().enumerate() {
            let left = i % 2 == 0;
            let x = if left { 14. } else { 108. };
            let y = 33. + (i / 2) as f32 * 43.;
            let value = self.temperature(self.s()["brakeTempC"][i].as_f64());
            p.rounded(
                if left { 76. } else { 98. },
                y + 9.,
                8.,
                22.,
                2.,
                self.accent,
            );
            p.text(self.tr(wheel), x, y, 60., 13., 11., DIM, false, true)?;
            let ink = self.wheel_color("brake-temp", i).unwrap_or(WHITE);
            p.text(&value, x, y + 12., 60., 28., 26., ink, true, true)?;
        }
        p.rect(19., 120., 144., 1., RAIL);
        let (label, value) = self.temperature_readout();
        p.text(
            self.tr(label),
            19.,
            123.,
            80.,
            25.,
            12.,
            DIM,
            false,
            false,
        )?;
        p.right(&value, 97., 123., 65., 25., 19., WHITE, true)?;
        for (y, label, key, color) in [
            (153., "Тормоз", "brake", RED),
            (177., "Газ", "throttle", GREEN),
        ] {
            p.text(self.tr(label), 19., y, 50., 18., 12., WHITE, false, false)?;
            if let Some(value) = self.num(key) {
                p.rev_strip(70., y + 3., 93., 12., 14, value, color, RAIL);
            } else {
                p.text("—", 70., y, 93., 18., 15., DIM, true, true)?;
            }
        }
        Ok(())
    }

    pub(super) fn race_center(
        &self,
        p: &mut Painter,
        gear: &str,
        speed: &str,
        unit: &str,
        rpm: f64,
        highlight: Color,
    ) -> Result<()> {
        let x = SIZE.0 / 2. - 80.;
        let y = SIZE.1 / 2. - 54.;
        p.rev_strip(x, 12., 160., 13., 18, rpm, highlight, RAIL);
        p.text(speed, x, 26., 78., 27., 29., WHITE, true, true)?;
        p.text(unit, x, 50., 78., 14., 11., DIM, false, true)?;
        p.rect(x + 79., 31., 1., 28., RAIL);
        p.text(
            &self.number("rpm", 0),
            x + 81.,
            26.,
            79.,
            27.,
            26.,
            highlight,
            true,
            true,
        )?;
        p.text("RPM", x + 81., 50., 79., 14., 11., DIM, false, true)?;
        p.rounded(x, y, 160., 108., 5., highlight);
        centered_gear(p, gear, 116., contrast(highlight))
    }

    pub(super) fn race_page(&self, p: &mut Painter, page: usize) -> Result<()> {
        let (left, strip) = if self.key == "dash-stint" {
            (12., 12.)
        } else {
            (346., 178.)
        };
        if page == OVERVIEW {
            self.overview_tyres(p, left, 12., 158., 132.)?;
            for (i, field) in [0, 2].into_iter().enumerate() {
                let x = left + i as f32 * 80.;
                let (label, value, _) = self.fuel_readout(field);
                p.rounded(x, 147., 78., 55., 4., 0x1b2531);
                p.text(&label.to_uppercase(), x, 149., 78., 18., 11., DIM, true, true)?;
                p.text(&value, x, 165., 78., 35., 28., WHITE, true, true)?;
            }
            // Stint and Thermal already display the temperature in their fixed sidebar.
            let field = if self.key == "dash-duel" { 3 } else { 1 };
            let (label, value, _) = self.fuel_readout(field);
            p.rounded(178., 178., 160., 24., 3., 0x1b2531);
            p.text(&label, 184., 178., 92., 24., 12., DIM, true, false)?;
            return p.right(&value, 276., 178., 56., 24., 17., self.accent, true);
        }
        for i in 0..4 {
            if page < 3 {
                let x = left + (i % 2) as f32 * 80.;
                let y = 12. + (i / 2) as f32 * 82.;
                let (label, value, unit) = self.wheel_readout(page, i);
                let (label_ink, value_ink) = self.wheel_inks(page, i, WHITE);
                p.rect(x, y, 78., 80., if i < 2 { 0x1b2531 } else { 0x121a24 });
                p.text(&label, x, y + 4., 78., 18., 12., label_ink, page == 2, true)?;
                let size = if value.chars().count() > 4 { 25. } else { 31. };
                p.text(&value, x, y + 22., 78., 36., size, value_ink, true, true)?;
                p.text(unit, x, y + 57., 78., 18., 12., DIM, false, true)?;
                continue;
            }
            let top = 12. + i as f32 * 41.;
            let (label, value, ink) = self.readout(page, i);
            p.rect(
                left,
                top,
                158.,
                39.,
                if i % 2 == 0 { 0x1b2531 } else { 0x121a24 },
            );
            p.text(
                &label.to_uppercase(),
                left,
                top + 1.,
                158.,
                14.,
                11.,
                DIM,
                false,
                true,
            )?;
            p.text(&value, left, top + 14., 158., 25., 25., ink, true, true)?;
        }
        self.race_strip(p, strip, page)
    }

    fn race_strip(&self, p: &mut Painter, x: f32, page: usize) -> Result<()> {
        let ink = self.accent;
        let message = match page {
            0 => format!("{}   /   {}", self.tr("Ход подвески"), self.tr("Скольжение")),
            1 if self.is_ac() && self.key == "dash-thermal" => self.tr("Пик тормозов").into(),
            1 if self.is_ac() => format!("{}   /   {}", self.tr("Пик тормозов"), self.tr("Температура")),
            1 => {
                let primary = if self.key == "dash-thermal" { "Диски" } else { "Температура" };
                format!("{}   /   {}", self.tr("Колодки"), self.tr(primary))
            }
            _ if self.is_ac() => format!("{}   {}", self.tr("Шины"), self.compound()),
            _ => format!("{}   {}", self.tr("Комплект шин"), self.number("currentTyreSet", 0)),
        };
        p.opacity = 0.15;
        p.rounded(x, 179., 326., 23., 3., ink);
        p.opacity = 1.;
        p.rect(x, 179., 3., 23., ink);
        p.text(&message, x + 5., 179., 316., 23., 15., ink, true, true)
    }
}
