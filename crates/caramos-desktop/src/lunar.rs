#![forbid(unsafe_code)]

//! Âm lịch Việt Nam (1800–2199, múi giờ UTC+7) — đồng bộ bảng thiên văn chuẩn CaramOS gốc.
//!
//! Dùng bảng nén bit 400 năm (`FIRST_YEAR..=2199`, mỗi năm 1 số `u32`):
//! - bit `0..=5`: số ngày từ 1/1 dương lịch tới mùng 1 Tết âm lịch năm đó
//! - bit `6..=9`: tháng nhuận (0 nếu không nhuận, 1..=12 nếu nhuận sau tháng đó)
//! - bit `10..=22`: độ dài từng tháng âm lịch (0 = 29 ngày, 1 = 30 ngày)

/// Năm đầu tiên trong bảng âm lịch Việt Nam.
pub const LUNAR_FIRST_YEAR: i32 = 1800;

/// Bảng 400 năm âm lịch Việt Nam (1800–2199), chuẩn hóa từ `tools/lunar/lunar_table.py` của CaramOS gốc.
#[rustfmt::skip]
const LUNAR_YEARS: [u32; 400] = [
    0x4ad518, 0x2b582b, 0x1b5021, 0x36a496, 0x3b2429, // 1800
    0x3a49de, 0x1a4c30, 0x149c25, 0x295d5a, 0x256c2c, // 1805
    0x2d6822, 0x5b50d8, 0x1d502b, 0x1d241f, 0x5a4c94, // 1810
    0x2a4c27, 0x54ad9c, 0x14b42e, 0x25b423, 0x2da919, // 1815
    0x36a82c, 0x2e9021, 0x6d24d6, 0x352429, 0x6a55de, // 1820
    0x2a5830, 0x14b825, 0x2ab55a, 0x2b542d, 0x36a822, // 1825
    0x769118, 0x3a902b, 0x752a60, 0x352832, 0x2a5827, // 1830
    0x54d99c, 0x15682f, 0x2b5423, 0x5b4919, 0x1d482c, // 1835
    0x3a9421, 0x5928d6, 0x192c28, 0x2a6ddd, 0x2ab430, // 1840
    0x15a825, 0x2d655a, 0x2ea42d, 0x2d4823, 0x6c9517, // 1845
    0x2c942a, 0x692e1f, 0x295432, 0x2ab426, 0x55b1dc, // 1850
    0x16d02f, 0x36a424, 0x764959, 0x3a482c, 0x349421, // 1855
    0x6934d6, 0x295828, 0x4ada1d, 0x2b6830, 0x1b5026, // 1860
    0x3aa55a, 0x3d242d, 0x3a4823, 0x349918, 0x14ac29, // 1865
    0x295e9e, 0x256c31, 0x2d6827, 0x5b519c, 0x1d902f, // 1870
    0x1d2424, 0x5a4d59, 0x2a4c2b, 0x14ac20, 0x296cd5, // 1875
    0x2ab428, 0x55a9dd, 0x36a830, 0x2e9026, 0x6d255b, // 1880
    0x35242d, 0x2a5422, 0x54b517, 0x14d82a, 0x2ab41e, // 1885
    0x56a894, 0x16c827, 0x36959c, 0x3a942e, 0x352824, // 1890
    0x2a5959, 0x2a5c2b, 0x155820, 0x2ad4d5, 0x2b5428, // 1895
    0x5b4a1e, 0x1d4831, 0x1a9426, 0x592d5b, 0x192c2e, // 1900
    0x326c22, 0x556918, 0x15a82b, 0x2da420, 0x5d4895, // 1905
    0x2d4828, 0x6c959d, 0x2c9430, 0x292c24, 0x52ad59, // 1910
    0x0ab42c, 0x15b421, 0x2da4d6, 0x36a429, 0x7649df, // 1915
    0x3a4832, 0x349426, 0x69359b, 0x29582e, 0x0ad823, // 1920
    0x56d517, 0x1b502b, 0x3aa420, 0x7a4896, 0x3a4828, // 1925
    0x34999d, 0x14ac2f, 0x295c24, 0x535959, 0x0d682c, // 1930
    0x1b5421, 0x5b24d7, 0x1d2429, 0x5a4e1e, 0x2a5431, // 1935
    0x14ac26, 0x296d9a, 0x2ab42d, 0x15a823, 0x6d5518, // 1940
    0x2e902b, 0x2d2420, 0x6a5495, 0x2a5428, 0x54b5dc, // 1945
    0x15582f, 0x2ad424, 0x56a95a, 0x17482c, 0x369421, // 1950
    0x7528d7, 0x39282a, 0x325a1e, 0x2a5c30, 0x155826, // 1955
    0x2ad59b, 0x2b642d, 0x1b4823, 0x3a9518, 0x1c942b, // 1960
    0x192c1f, 0x325cd4, 0x126c27, 0x156ddc, 0x15ac2e, // 1965
    0x2da424, 0x5d495a, 0x2d482d, 0x2c9421, 0x692d16, // 1970
    0x293429, 0x52ae1e, 0x0ab430, 0x16b425, 0x2da99b, // 1975
    0x36a42e, 0x364823, 0x749518, 0x34942b, 0x295420, // 1980
    0x52b494, 0x12d827, 0x16d5dc, 0x1b542f, 0x3b2424, // 1985
    0x7a495a, 0x3a482d, 0x349822, 0x2958d6, 0x295c28, // 1990
    0x555a1e, 0x15a831, 0x2d5425, 0x5b255b, 0x1d242e, // 1995
    0x1a4c23, 0x54ad17, 0x14ac2a, 0x296c1f, 0x556895, // 2000
    0x15a827, 0x2d95dc, 0x2e942f, 0x352425, 0x6a5559, // 2005
    0x2a542c, 0x14b421, 0x2ab516, 0x2ad428, 0x56aa5e, // 2010
    0x174831, 0x369426, 0x75299b, 0x39282e, 0x325823, // 2015
    0x64b918, 0x15582a, 0x2ad41f, 0x56c895, 0x1b4828, // 2020
    0x3a959c, 0x1c942f, 0x192c24, 0x325d59, 0x12ac2b, // 2025
    0x156c20, 0x2b68d6, 0x2da829, 0x5d4ade, 0x2e4831, // 2030
    0x2c9426, 0x692d9b, 0x29342d, 0x12b422, 0x256d57, // 2035
    0x16b42a, 0x2ea81f, 0x6d4895, 0x364828, 0x7495dd, // 2040
    0x34942f, 0x295424, 0x52b559, 0x12d82c, 0x1ad420, // 2045
    0x36a8d6, 0x3b2829, 0x3a4a1f, 0x3a4c30, 0x349826, // 2050
    0x29599b, 0x296c2d, 0x156822, 0x2b5517, 0x2d542a, // 2055
    0x1d2820, 0x3a4cd4, 0x2a4c27, 0x54addc, 0x14ac2f, // 2060
    0x2a6c23, 0x556959, 0x15a82c, 0x2d9421, 0x5d2916, // 2065
    0x352829, 0x6a561e, 0x325431, 0x24b425, 0x2ab59a, // 2070
    0x2ad42d, 0x16a823, 0x369517, 0x3a942a, 0x352820, // 2075
    0x7454d5, 0x325827, 0x6559dc, 0x15582f, 0x2ad424, // 2080
    0x5ad159, 0x1b502c, 0x3a9421, 0x3a2917, 0x1a2c28, // 2085
    0x525e1d, 0x12ac30, 0x256c25, 0x2b699a, 0x2da82d, // 2090
    0x1d5023, 0x5c9518, 0x2d142a, 0x2a2c1f, 0x54ac94, // 2095
    0x12b427, 0x25addc, 0x16d42f, 0x36a825, 0x6d515b, // 2100
    0x36882d, 0x351422, 0x6a3517, 0x2a542a, 0x52b65e, // 2105
    0x135831, 0x2ad426, 0x36a99c, 0x3b282e, 0x3a8824, // 2110
    0x751919, 0x35282c, 0x2a5820, 0x54d8d5, 0x156828, // 2115
    0x2b55dd, 0x2d942f, 0x1d4825, 0x3a955a, 0x2a942d, // 2120
    0x152c21, 0x2a5d16, 0x2aac29, 0x556adf, 0x15a831, // 2125
    0x2da426, 0x6d499c, 0x35482f, 0x2c5423, 0x692d58, // 2130
    0x25342b, 0x2ab420, 0x55a895, 0x16c828, 0x36a5dd, // 2135
    0x3aa430, 0x364825, 0x74555a, 0x34982d, 0x255822, // 2140
    0x4ab516, 0x2b5829, 0x1b501f, 0x36a454, 0x3aa426, // 2145
    0x3a499c, 0x1a2c2e, 0x149c23, 0x255d57, 0x256c2a, // 2150
    0x2b6820, 0x5b50d6, 0x1d5028, 0x5d25dd, 0x2d2430, // 2155
    0x2a4c25, 0x54ad99, 0x14b42c, 0x25b421, 0x4da917, // 2160
    0x36a829, 0x6e929f, 0x369032, 0x352427, 0x6a559b, // 2165
    0x2a582e, 0x14b823, 0x2ab558, 0x2ad42a, 0x16a820, // 2170
    0x7694d5, 0x3a9029, 0x7529dd, 0x352830, 0x2a5825, // 2175
    0x54d99a, 0x15682c, 0x2b5421, 0x5b2917, 0x1d482a, // 2180
    0x3a941e, 0x592894, 0x192c26, 0x2a5d9b, 0x2aac2d, // 2185
    0x156823, 0x2d5558, 0x2ea42b, 0x2d4820, 0x6c94d5, // 2190
    0x2c9428, 0x692ddd, 0x29342f, 0x0ab424, 0x55ad99, // 2195
];

const HEAVENLY_STEMS: [&str; 10] = [
    "Giáp", "Ất", "Bính", "Đinh", "Mậu", "Kỷ", "Canh", "Tân", "Nhâm", "Quý",
];

const EARTHLY_BRANCHES: [&str; 12] = [
    "Tý", "Sửu", "Dần", "Mão", "Thìn", "Tỵ", "Ngọ", "Mùi", "Thân", "Dậu", "Tuất", "Hợi",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LunarDate {
    pub day: u8,
    pub month: u8,
    pub year: i32,
    pub leap: bool,
}

impl LunarDate {
    /// Trả về `true` nếu là ngày mùng 1 hoặc ngày rằm (15 âm lịch).
    pub fn is_notable(self) -> bool {
        self.day == 1 || self.day == 15
    }

    /// Tên tháng âm lịch tiếng Việt (Giêng, Chạp, kèm "nhuận" nếu là tháng nhuận).
    pub fn month_name_vi(self) -> String {
        let base = match self.month {
            1 => "Giêng".to_string(),
            12 => "Chạp".to_string(),
            m => m.to_string(),
        };
        if self.leap {
            format!("{} nhuận", base)
        } else {
            base
        }
    }

    /// Năm Can Chi tiếng Việt (ví dụ: `2026` → `"Bính Ngọ"`).
    pub fn year_can_chi(self) -> String {
        let stem_idx = ((self.year + 6).rem_euclid(10)) as usize;
        let branch_idx = ((self.year + 8).rem_euclid(12)) as usize;
        let stem = HEAVENLY_STEMS.get(stem_idx).copied().unwrap_or("Giáp");
        let branch = EARTHLY_BRANCHES.get(branch_idx).copied().unwrap_or("Tý");
        format!("{} {}", stem, branch)
    }

    /// Dòng rút gọn hiển thị trên thanh tác vụ (chuẩn CaramOS Today/Clock).
    pub fn format_short_vi(self) -> String {
        let m = self.month_name_vi();
        if self.day == 1 {
            format!("Mùng 1 tháng {}", m)
        } else if self.day == 15 {
            format!("Rằm tháng {}", m)
        } else if self.leap {
            format!("{}/{} nhuận âm lịch", self.day, self.month)
        } else {
            format!("{}/{} âm lịch", self.day, self.month)
        }
    }

    /// Dòng đầy đủ kèm năm Can Chi cho tooltip và trang Lịch.
    pub fn format_full_vi(self) -> String {
        format!(
            "Ngày {} tháng {} năm {}",
            self.day,
            self.month_name_vi(),
            self.year_can_chi()
        )
    }

    /// Pha mặt trăng xấp xỉ trong khoảng `[0.0, 1.0)` (0.0 = sóc/mùng 1, 0.5 = vọng/rằm).
    pub fn moon_phase(self) -> f64 {
        ((f64::from(self.day.saturating_sub(1))) / 29.53).clamp(0.0, 0.999)
    }
}

pub fn is_gregorian_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn gregorian_month_length(year: i32, month: u8) -> u8 {
    match month {
        2 => {
            if is_gregorian_leap_year(year) {
                29
            } else {
                28
            }
        }
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => 0,
    }
}

/// Đổi ngày dương lịch (`year`, `month` 1..=12, `day` 1..=31) sang Âm lịch Việt Nam (UTC+7).
/// Trả về `None` nếu ngày không hợp lệ hoặc nằm ngoài phạm vi 1800–2199.
pub fn solar_to_lunar(year: i32, month: u8, day: u8) -> Option<LunarDate> {
    let year_count = LUNAR_YEARS.len() as i32;
    if year < LUNAR_FIRST_YEAR || year > LUNAR_FIRST_YEAR + year_count {
        return None;
    }
    let max_day = gregorian_month_length(year, month);
    if max_day == 0 || day == 0 || day > max_day {
        return None;
    }

    let mut days: i32 = i32::from(day) - 1;
    for m in 1..month {
        days += i32::from(gregorian_month_length(year, m));
    }

    let mut idx: i32 = year - LUNAR_FIRST_YEAR;
    let mut lunar_year = year;
    let tet_offset = if idx < year_count {
        LUNAR_YEARS.get(idx as usize).map(|e| (e & 63) as i32)
    } else {
        None
    };

    if idx == year_count || tet_offset.is_some_and(|off| days < off) {
        idx -= 1;
        lunar_year -= 1;
        days += if is_gregorian_leap_year(lunar_year) {
            366
        } else {
            365
        };
    }
    if idx < 0 {
        return None;
    }

    let entry = *LUNAR_YEARS.get(idx as usize)?;
    days -= (entry & 63) as i32;
    if days < 0 {
        return None;
    }

    let leap_month = ((entry >> 6) & 15) as usize;
    let month_count = if leap_month > 0 { 13 } else { 12 };

    for place in 0..month_count {
        let len = 29 + (((entry >> (10 + place)) & 1) as i32);
        if days < len {
            let lunar_month = if leap_month > 0 && place >= leap_month {
                place as u8
            } else {
                (place + 1) as u8
            };
            let is_leap = leap_month > 0 && place == leap_month;
            return Some(LunarDate {
                day: (days + 1) as u8,
                month: lunar_month,
                year: lunar_year,
                leap: is_leap,
            });
        }
        days -= len;
    }
    None
}

/// Trả về ngày dương lịch `(year, month, day)` của mùng 1 Tết Nguyên Đán năm `lunar_year` (1800..=2199).
pub fn tet_solar_date(lunar_year: i32) -> Option<(i32, u8, u8)> {
    let idx = usize::try_from(lunar_year - LUNAR_FIRST_YEAR).ok()?;
    let entry = *LUNAR_YEARS.get(idx)?;
    let offset = (entry & 63) as u8; // số ngày kể từ 1/1 (0 = 1/1)
    let jan_len = gregorian_month_length(lunar_year, 1);
    if offset < jan_len {
        Some((lunar_year, 1, offset + 1))
    } else {
        Some((lunar_year, 2, offset - jan_len + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vietnamese_tet_and_lunar_dates_match_utc7() {
        // Tết Nguyên Đán Việt Nam nổi tiếng:
        assert_eq!(tet_solar_date(2024), Some((2024, 2, 10))); // Giáp Thìn
        assert_eq!(tet_solar_date(2025), Some((2025, 1, 29))); // Ất Tỵ
        assert_eq!(tet_solar_date(2026), Some((2026, 2, 17))); // Bính Ngọ
        assert_eq!(tet_solar_date(2027), Some((2027, 2, 6))); // Đinh Mùi

        let tet_2026 = solar_to_lunar(2026, 2, 17);
        assert_eq!(
            tet_2026,
            Some(LunarDate {
                day: 1,
                month: 1,
                year: 2026,
                leap: false
            })
        );
        if let Some(d) = tet_2026 {
            assert_eq!(d.year_can_chi(), "Bính Ngọ");
            assert_eq!(d.format_short_vi(), "Mùng 1 tháng Giêng");
            assert!(d.is_notable());
        }

        // Ngày 30 Tết 2025 (16/2/2026 là ngày cuối tháng Chạp Ất Tỵ)
        let eve_2026 = solar_to_lunar(2026, 2, 16);
        assert_eq!(eve_2026.map(|d| (d.month, d.year)), Some((12, 2025)));
    }

    #[test]
    fn invalid_dates_and_out_of_range_return_none() {
        assert_eq!(solar_to_lunar(1799, 12, 31), None);
        assert_eq!(solar_to_lunar(2201, 1, 1), None);
        assert_eq!(solar_to_lunar(2026, 2, 29), None); // 2026 không nhuận
        assert!(solar_to_lunar(2024, 2, 29).is_some()); // 2024 nhuận
        assert_eq!(solar_to_lunar(2026, 13, 1), None);
        assert_eq!(solar_to_lunar(2026, 0, 1), None);
        assert_eq!(solar_to_lunar(2026, 4, 31), None);
    }
}
