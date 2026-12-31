use std::time::{Duration, Instant};

use gori_core::{Edit, Engine};

const TONES: &str = "sfrxj";

const TONED_VOWELS: [&str; 12] = [
    "aáàảãạ",
    "ăắằẳẵặ",
    "âấầẩẫậ",
    "eéèẻẽẹ",
    "êếềểễệ",
    "iíìỉĩị",
    "oóòỏõọ",
    "ôốồổỗộ",
    "ơớờởỡợ",
    "uúùủũụ",
    "ưứừửữự",
    "yýỳỷỹỵ",
];

const COMMON_WORDS: &str = "
    và của là có không được người trong cho một những các với này đã khi đến từ về như để
    ra vào lên xuống trên dưới sau trước ngoài giữa cũng thì mà nhưng nếu vì nên hay hoặc
    rất quá lắm hơn nhất đang sẽ vẫn còn chỉ mới đều cả mọi mỗi từng tất nhiều ít vài
    tôi bạn anh chị em nó họ mình chúng ta ông bà cô chú bác cháu con bố mẹ vợ chồng
    làm nói đi ăn uống ngủ chạy đứng ngồi nằm nhìn thấy nghe biết hiểu nghĩ nhớ quên yêu ghét
    thích muốn cần phải nhận gửi viết đọc học dạy hỏi trả lời gọi mua bán mở đóng bật tắt
    sửa lỗi chữa thêm xóa bỏ giữ lấy đưa mang đặt để tìm kiếm chọn dùng thử kiểm tra xem
    nhà cửa đường phố xe máy tàu thuyền sông núi biển trời đất nước lửa gió mưa nắng
    ngày tháng năm tuần giờ phút giây sáng trưa chiều tối đêm hôm nay mai qua
    hai ba bốn sáu bảy tám chín mười trăm nghìn triệu tỷ số
    đỏ xanh vàng trắng đen tím nâu hồng xám cam
    lớn nhỏ cao thấp dài ngắn rộng hẹp nặng nhẹ nhanh chậm mạnh yếu cũ đẹp xấu tốt tệ
    cơm phở bún bánh thịt cá tôm rau trái chuối dừa bưởi trà sữa rượu bia muối đường mắm
    quốc gia tiếng việt chữ nghĩa câu văn thơ nhạc phim ảnh báo sách vở bút giấy
    công việc dự án khách hàng tiền lương hợp đồng thuế giá mức phí lãi vốn
    máy tính mạng dữ liệu bảng cột dòng khóa mã nguồn hàm biến lớp lệnh chạy dừng nhánh
    hệ thống tài khoản mật khẩu đăng nhập thoát quyền truy cập bảo mật cấu hình phiên bản
    quý thúy khỏe hòa hoàn thuở huế huỳnh quỳnh khuya khuỷu xoáy ngoài xoài khoét
    già giết giếng giúp giống giáo gì gìn giữ nghiêng nghiệp nguyễn nguyên chuyện khuyên
    tuyệt duyệt quyết quyển quân quận quanh quen quả quà quạt quay quậy quét quê quần
    bếp bê bơ bò bó bỏ bụi cỏ cọ cớ cờ cỡ dỗ dễ đó đủ đâu đây đợi đổi đúng
    hả hè hẹn hứa hướng hoa kẻ kể kế kệ khó kỹ lá lạ lẽ lễ lý lỡ lơ má mẻ mỏ mơ mờ
    nợ nở nữa nửa nơi nỗi ổn ở ơn ớt phá phở rồi rẻ rỉ sẵn sợ sơ sở tê tên tế tí tớ tơ tờ
    thể thế thẻ thư thứ thử thưa trễ trẻ trừ tủ tử tự túi ủng ưu ướt ừ vé vẽ vỡ vụ vừa xa xưa
    ý yên yếu loa lúa mía bìa chia khoai choàng khoảng hoạt thoại loại oán chuột
    chuẩn xuất luật thuật khuây huệ thuê hươu bướu cứu lưu nghỉ nghề ngành ngắt
";

#[derive(Default)]
struct TextField {
    engine: Engine,
    text: String,
}

fn last_word_len(text: &str) -> usize {
    text.chars().rev().take_while(|c| c.is_alphabetic()).count()
}

impl TextField {
    fn apply(&mut self, edit: &Edit, max_backspaces: usize) {
        assert!(
            edit.backspaces <= max_backspaces,
            "{edit:?} deletes past the word in {:?}",
            self.text
        );
        let kept_len = self.text.chars().count() - edit.backspaces;
        self.text = self.text.chars().take(kept_len).collect();
        self.text.push_str(&edit.insert);
    }

    fn press(&mut self, key: char) {
        if key == '<' {
            self.engine.backspace();
            self.text.pop();
            return;
        }
        if key.is_ascii_alphabetic() {
            match self.engine.letter(key) {
                Some(edit) => self.apply(&edit, last_word_len(&self.text)),
                None => self.text.push(key),
            }
            return;
        }
        if let Some(edit) = self.engine.separator(key) {
            self.apply(&edit, last_word_len(&self.text));
        }
        self.text.push(key);
    }

    fn type_keys(&mut self, keys: &str) {
        for key in keys.chars() {
            self.press(key);
        }
    }

    fn swap(&mut self) {
        let edit = self.engine.swap_last_word().expect("a word to swap");
        let word_len = last_word_len(&self.text);
        let is_after_separator = word_len == 0;
        if is_after_separator {
            let mut without_separator = self.text.clone();
            without_separator.pop();
            self.apply(&edit, last_word_len(&without_separator) + 1);
            return;
        }
        self.apply(&edit, word_len);
    }
}

fn typed(keys: &str) -> String {
    let mut field = TextField::default();
    field.type_keys(keys);
    field.text
}

#[track_caller]
fn assert_typed(cases: &[(&str, &str)]) {
    for (keys, expected) in cases {
        assert_eq!(typed(keys), *expected, "keys {keys:?}");
    }
}

fn split_tone(letter: char) -> (char, Option<char>) {
    for row in TONED_VOWELS {
        if let Some(column) = row.chars().position(|c| c == letter) {
            let base = row.chars().next().unwrap();
            let tone = column.checked_sub(1).and_then(|i| TONES.chars().nth(i));
            return (base, tone);
        }
    }
    (letter, None)
}

fn shape_keys(letter: char) -> (char, Option<char>) {
    match letter {
        'ă' => ('a', Some('w')),
        'â' => ('a', Some('a')),
        'ê' => ('e', Some('e')),
        'ô' => ('o', Some('o')),
        'ơ' => ('o', Some('w')),
        'ư' => ('u', Some('w')),
        _ => (letter, None),
    }
}

/// A shape key never comes after the tone key: "there" is not a usual way to type "thể".
fn usual_keys(word: &str) -> Vec<String> {
    let letters: Vec<(char, Option<char>)> = word.chars().map(split_tone).collect();
    let tone = letters.iter().find_map(|(_, tone)| *tone);
    let is_vowel = |c: char| "aăâeêioôơuưy".contains(c);
    let is_onset_glide = |i: usize| word.starts_with("qu") && i == 1;
    let last_vowel = letters
        .iter()
        .enumerate()
        .rposition(|(i, (base, _))| is_vowel(*base) && !is_onset_glide(i));

    let mut key_strings = Vec::new();
    for is_shape_late in [false, true] {
        for tone_place in 0..3 {
            if is_shape_late && tone_place == 0 {
                continue;
            }
            let mut keys = String::new();
            let mut late_shapes = String::new();
            for (i, (base, letter_tone)) in letters.iter().enumerate() {
                if *base == 'đ' {
                    keys.push_str("dd");
                    continue;
                }
                let (letter_key, shape) = shape_keys(*base);
                keys.push(letter_key);
                if let Some(shape) = shape {
                    if !is_shape_late {
                        keys.push(shape);
                    } else if !late_shapes.contains(shape) {
                        late_shapes.push(shape);
                    }
                }
                if tone_place == 0 {
                    keys.extend(letter_tone);
                }
                if Some(i) == last_vowel {
                    keys.push_str(&late_shapes);
                    if tone_place == 1 {
                        keys.extend(tone);
                    }
                }
            }
            if tone_place == 2 {
                keys.extend(tone);
            }
            key_strings.push(keys);
        }
    }
    key_strings.sort();
    key_strings.dedup();
    key_strings
}

#[test]
fn types_vietnamese() {
    assert_typed(&[
        ("tieengs vieetj ", "tiếng việt "),
        ("nguowif ddoongf ", "người đồng "),
        ("ddwowngf ", "đường "),
        (
            "hoaf thuys khoer quys hoanf thuyeenf ",
            "hòa thúy khỏe quý hoàn thuyền ",
        ),
        ("gif giaf gieets gieengs ", "gì già giết giếng "),
        ("thuowr ", "thuở "),
        ("muaw ", "mưa "),
        ("mwa ", "mưa "),
        ("quaan ", "quân "),
        ("nghieeng ", "nghiêng "),
        ("xoays ", "xoáy "),
        ("uwf ", "ừ "),
        ("tw w ", "tư ư "),
        ("quawngr quows cuuw nuis ", "quẳng quớ cưu núi "),
        ("quoocs ", "quốc "),
    ]);
}

#[test]
fn keeps_the_case_of_the_first_key() {
    assert_typed(&[
        ("TIEENGS ", "TIẾNG "),
        ("Ddi ", "Đi "),
        ("DDi ", "Đi "),
        ("dDi ", "đi "),
        ("W ", "Ư "),
        ("Quoocs ", "Quốc "),
    ]);
}

#[test]
fn accepts_late_shape_and_tone_keys() {
    assert_typed(&[
        ("tiengse ", "tiếng "),
        ("dand ", "đan "),
        ("duongdwf ", "đường "),
        ("vietej ", "việt "),
        ("hofa ", "hòa "),
        ("hasf hasz ", "hà ha "),
    ]);
}

#[test]
fn keeps_abbreviations_with_stroked_d() {
    assert_typed(&[
        ("ddc ko ", "đc ko "),
        ("ddt ddk ", "đt đk "),
        ("vs ", "vs "),
        ("sddt ", "sđt "),
        ("vndd ", "vnđ "),
        ("VNDD ", "VNĐ "),
        ("html css dhcpd ", "html css dhcpd "),
        ("sddta ", "sddta "),
        ("hdd tdd bdd ", "hdd tdd bdd "),
        ("50dd ", "50đ "),
        ("50dd<dd ", "50đ "),
        ("dd", "đ"),
        ("dd ", "dd "),
        ("YYYY-MM-DD ", "YYYY-MM-DD "),
    ]);
}

#[test]
fn keeps_units_after_a_digit() {
    assert_typed(&[
        ("65W ", "65W "),
        ("5kW 5kw ", "5kW 5kw "),
        ("3.5MW ", "3.5MW "),
        ("100vw ", "100vw "),
        ("65 w ", "65 ư "),
        ("65tw ", "65tư "),
    ]);
}

#[test]
fn shows_impossible_vietnamese_as_typed_at_once() {
    for word in [
        "what", "window", "class", "for", "file", "fix", "server", "deploy", "with", "view",
        "nginx", "ngi",
    ] {
        assert_eq!(typed(word), word);
    }
}

#[test]
fn never_puts_a_horned_u_after_k() {
    assert_typed(&[
        ("kw", "kw"),
        ("kwi", "kwi"),
        ("kwif", "kwif"),
        ("Kwiff", "Kwiff"),
        ("kuw", "kuw"),
        ("kw kwiff ", "kw kwiff "),
        ("ko kas kow cw khw ", "ko ká kơ cư khư "),
    ]);
}

#[test]
fn keeps_english_words() {
    for text in [
        "his ",
        "how ",
        "see ",
        "of ",
        "there ",
        "user ",
        "tests ",
        "password ",
        "message ",
        "issue ",
        "www.",
        "two ",
        "law ",
        "data ",
        "pass ",
        "less ",
        "miss ",
        "off ",
        "error ",
        "office ",
        "different ",
        "session ",
        "current ",
        "correct ",
        "Password ",
        "DDL ",
        "rest ",
        "war ",
        "wax ",
        "dose ",
        "hose ",
        "bore ",
        "deed ",
        "cors ",
        "useRef ",
        "toJSON ",
        "gorm ",
        "hono ",
        "isr ",
        "urn ",
        "marry ",
        "oss ",
        "Wi-Fi ",
        "tree ",
        "ORM ",
        "AST ",
        "ECS ",
        "ISP ",
        "OSX ",
        "SOS ",
        "hix ",
    ] {
        assert_eq!(typed(text), text);
    }
    assert_typed(&[("chayj test xong ", "chạy test xong ")]);
}

#[test]
fn uses_the_previous_word_for_ambiguous_words() {
    assert_typed(&[
        ("been ", "bên "),
        ("i have been ", "i have been "),
        ("i have to too ", "i have to too "),
        ("it's been ", "it's been "),
        ("Have been ", "Have been "),
        ("hasn't been ", "hasn't been "),
        ("test thus ", "test thú "),
        ("click been phair ", "click bên phải "),
        ("test its nhaats ", "test ít nhất "),
        ("on its own ", "on its own "),
        ("error max ", "error mã "),
        ("that roof ", "that roof "),
        ("xong roof ", "xong rồ "),
        ("go last ", "go last "),
        ("then last ", "then last "),
        ("the last ", "the last "),
        ("fix cow ", "fix cơ "),
        ("fix bug. Last nuwax ", "fix bug. Lát nữa "),
        ("fix bug! last ", "fix bug! lát "),
        ("(fix bug). last ", "(fix bug). lát "),
        ("fix\tlast ", "fix\tlát "),
        ("fix.last ", "fix.last "),
        ("fix, last ", "fix, last "),
        ("i have beenf ", "i have bền "),
        ("have nhaf been ", "have nhà bên "),
        ("have\nbeen ", "have\nbên "),
        ("that too ", "that too "),
        ("k too ", "k tô "),
        ("did, ", "đi, "),
        ("lamf did, ", "làm đi, "),
        ("merge did ", "merge đi "),
        ("Did ", "Đi "),
        ("how did ", "how did "),
        ("What did ", "What did "),
        ("they did, ", "they did, "),
        ("didn't ", "didn't "),
        ("toois dad ", "tối đa "),
        ("my dad ", "my dad "),
        ("what did dad ", "what did dad "),
        ("also did ", "also did "),
        ("em hoir a dad ", "em hỏi a đa "),
        ("support dad ", "support đa "),
        ("tooi dads ", "tôi đá "),
        ("test dads ", "test đá "),
        ("the dads ", "the dads "),
        ("didd ", "did "),
        ("dadd ", "dad "),
        ("dadds ", "dads "),
    ]);

    let mut field = TextField::default();
    field.type_keys("have ");
    field.engine.reset();
    field.type_keys("been ");
    assert_eq!(field.text, "have bên ");
}

#[test]
fn prefers_vietnamese_for_theme_there_these_and_this() {
    assert_typed(&[
        ("theme ", "thêm "),
        ("baams theme, ", "bấm thêm, "),
        ("app theme ", "app thêm "),
        ("dark theme ", "dark theme "),
        ("The theme ", "The theme "),
        ("cos there ", "có thể "),
        ("nhuw these, ", "như thế, "),
        ("anh there ", "anh thể "),
        ("there is ", "there is "),
        ("These are ", "These are "),
        ("xong. There ", "xong. There "),
        ("xong\nthese ", "xong\nthese "),
        ("is there ", "is there "),
        ("all these ", "all these "),
        ("themes ", "themes "),
        ("cais this, ", "cái thí, "),
        ("anh this ", "anh thí "),
        ("This is ", "This is "),
        ("what is this ", "what is this "),
        ("xong. This ", "xong. This "),
    ]);
}

#[test]
fn a_doubled_last_key_keeps_the_english_word() {
    assert_typed(&[
        ("themee", "theme"),
        ("baams themee ", "bấm theme "),
        ("cos theree", "có there"),
        ("cos theree ", "có there "),
        ("nhuw thesee, ", "như these, "),
        ("cais thiss", "cái this"),
        ("cais thiss, ", "cái this, "),
        ("cais thiss<< ", "cái th "),
        ("THEREE ", "THERE "),
        ("carss ", "cars "),
        ("theree<", "ther"),
        ("theree<e ", "there "),
        ("theree <", "there"),
        ("cos theree<e ", "có thể "),
        ("cos theree <<<es ", "có thế "),
        ("theree<<ef ", "thề "),
        ("theree<<<<ieengs ", "tiếng "),
        ("warranty ", "warranty "),
        ("referred<<<f ", "rề "),
        ("cos beerrs<< ", "có bể "),
        ("cos therees<<s ", "có thế "),
        ("deferred ", "deferred "),
        ("wss://example.com ", "wss://example.com "),
        ("WSS ", "WSS "),
    ]);
}

#[test]
fn swaps_a_word_kept_english_by_a_doubled_key() {
    for (keys, english, vietnamese) in [
        ("cos theree ", "có there ", "có thể "),
        ("cos thesee ", "có these ", "có thế "),
        ("this ", "this ", "thí "),
        ("theree", "there", "thể"),
    ] {
        let mut field = TextField::default();
        field.type_keys(keys);
        assert_eq!(field.text, english);
        field.swap();
        assert_eq!(field.text, vietnamese);
        field.swap();
        assert_eq!(field.text, english);
    }
}

#[test]
fn swap_keeps_a_doubled_key_that_is_still_shown() {
    let mut field = TextField::default();
    field.type_keys("referred<<");
    assert_eq!(field.text, "referr");
    field.swap();
    field.swap();
    assert_eq!(field.text, "referr");
}

#[test]
fn cancels_a_modifier_pressed_twice() {
    assert_typed(&[
        ("tesst ", "test "),
        ("ass", "as"),
        ("aaa", "aa"),
        ("ddd", "dd"),
        ("ww", "w"),
        ("xooong ", "xoong "),
        ("messa", "messa"),
        ("mess", "mes"),
    ]);
}

#[test]
fn a_repeated_tone_key_cancels_the_tone_for_the_rest_of_the_word() {
    assert_typed(&[
        ("gorr", "gor"),
        ("gorri", "gori"),
        ("gorri ", "gori "),
        ("Gorri ", "Gori "),
        ("GORRI ", "GORI "),
        ("gorr ", "gor "),
        ("gorri<", "gor"),
        ("gorri<<<oi ", "goi "),
        ("tussan ", "tusan "),
        ("miffa ", "mifa "),
        ("boxxi ", "boxi "),
        ("pass ", "pass "),
        ("off ", "off "),
        ("coffee ", "coffee "),
        ("www", "www"),
        ("aaaa", "aaaa"),
    ]);
}

#[test]
fn a_third_tone_key_adds_the_second_letter_of_an_english_word() {
    assert_typed(&[
        ("boss", "bos"),
        ("boss ", "boss "),
        ("bosss", "boss"),
        ("bosss ", "boss "),
        ("Bosss, ", "Boss, "),
        ("BOSSS ", "BOSS "),
        ("bossses ", "bosses "),
        ("passs ", "pass "),
        ("misss ", "miss "),
        ("errr ", "err "),
        ("offf ", "off "),
        ("bosss<s ", "boss "),
    ]);
}

#[test]
fn a_corrected_typo_keeps_both_letters_of_an_english_word() {
    assert_typed(&[
        ("coffea<e ", "coffee "),
        ("coffr<ee ", "coffee "),
        ("horribla<e ", "horrible "),
        ("possiblq<e ", "possible "),
        ("affecq<t ", "affect "),
    ]);
}

#[test]
fn keeps_both_letters_of_other_forms_of_english_words() {
    for word in [
        "dissolving",
        "narrating",
        "baffling",
        "terrified",
        "hurried",
        "territories",
        "dissatisfaction",
        "pessimism",
        "sufficing",
        "hissed",
    ] {
        assert_eq!(typed(&format!("{word} ")), format!("{word} "));
    }
}

#[test]
fn a_word_too_long_to_track_shows_the_typed_keys() {
    assert_typed(&[
        ("sysstatmonitorin", "systatmonitorin"),
        ("sysstatmonitoring ", "sysstatmonitoring "),
    ]);
}

#[test]
fn keeps_both_letters_of_english_words_and_camel_case_names() {
    for word in [
        "currentUser",
        "errorMessage",
        "assertEquals",
        "sessionId",
        "isSet",
        "isError",
        "missingFields",
        "referrerUrl",
        "errored",
        "dessert",
        "caffeine",
        "affirm",
        "berries",
        "kissing",
        "errgroup",
    ] {
        assert_eq!(typed(word), word);
        assert_eq!(typed(&format!("{word} ")), format!("{word} "));
    }
    assert_typed(&[
        ("ass ", "as "),
        ("hiss ", "his "),
        ("tesst", "test"),
        ("russt ", "rust "),
        ("tooo ", "too "),
        ("yess ", "yes "),
        ("ww ", "w "),
        ("WW ", "W "),
        ("maxx ", "max "),
        ("coww ", "cow "),
        ("hixx ", "hix "),
        ("hajj ", "haj "),
        ("www ", "www "),
        ("yess", "yes"),
        ("xooong", "xoong"),
    ]);
}

#[test]
fn accepts_a_tone_after_a_long_o() {
    assert_typed(&[
        ("mooocs ", "moóc "),
        ("gooongf ", "goòng "),
        ("GOOONGF ", "GOÒNG "),
        ("mooosc ", "moóc "),
        ("mooocs<", "moó"),
    ]);
}

#[test]
fn keeps_the_case_of_a_cancelled_standalone_w() {
    assert_typed(&[("Ww", "W"), ("wW", "w"), ("WW", "W"), ("Uww", "Uw")]);
}

#[test]
fn follows_backspace_inside_a_word() {
    assert_typed(&[
        ("tieengs<", "tiến"),
        ("tieengs<g", "tiếng"),
        ("hoaf<", "hò"),
        ("what<<<as ", "was "),
        ("a<w ", "ư "),
        ("tesst<t ", "test "),
        ("theesr<<heer", "thể"),
    ]);
}

#[test]
fn keeps_typing_after_backspace_moves_the_expected_tone_or_horn() {
    assert_typed(&[
        ("toanf<", "toà"),
        ("toanf<n ", "toàn "),
        ("toanf<ns ", "toán "),
        ("toanf< ", "tòa "),
        ("nguowif< ", "nguờ "),
        ("nguowif<", "ngườ"),
        ("nguowif<i ", "người "),
        ("dduowcj<<ngf ", "đừng "),
        ("NGUOWIF<IS ", "NGƯỚI "),
    ]);
}

#[test]
fn continues_the_word_when_backspace_removes_its_separator() {
    assert_typed(&[
        ("tieeng <s ", "tiếng "),
        ("dduowc <j ", "được "),
        ("test <s ", "tests "),
        ("test <<t ", "test "),
        ("his <s ", "hiss "),
        ("this <<f ", "thì "),
        ("his <<f ", "hì "),
        ("have been <f ", "have beenf "),
        ("have nhaf <<<<been ", "have been "),
        ("tieeng  <s ", "tiêng s "),
        ("tieeng\n<s ", "tiêngs "),
        ("tieeng\t<s ", "tiêngs "),
        ("have nha <been ", "have nhabeen "),
    ]);
}

#[test]
fn swaps_inside_a_word() {
    let mut field = TextField::default();
    field.type_keys("tieengs");
    field.swap();
    assert_eq!(field.text, "tieengs");
    field.swap();
    assert_eq!(field.text, "tiếng");
    field.swap();
    field.type_keys("s<w ");
    assert_eq!(field.text, "tieengsw ");
}

#[test]
fn keeps_a_swapped_word_as_typed_after_a_backspace() {
    let mut field = TextField::default();
    field.type_keys("thif ");
    field.swap();
    field.type_keys("<<f ");
    assert_eq!(field.text, "thif ");
}

#[test]
fn gives_up_a_long_word_on_backspace() {
    for (key_count, is_followed) in [(16, true), (17, false)] {
        let mut field = TextField::default();
        field.type_keys(&format!("dd{}<", "k".repeat(key_count - 2)));
        assert_eq!(field.engine.swap_last_word().is_some(), is_followed);
        field.type_keys(" tieengs ");
        assert!(field.text.ends_with(" tiếng "));
    }
}

#[test]
fn stops_changing_a_word_after_its_seventeenth_key() {
    for word in ["currentUserSessionMessage", "internationalization"] {
        assert_eq!(typed(word), word);
        assert_eq!(typed(&format!("{word} ")), format!("{word} "));
    }

    let consonants = "k".repeat(15);
    assert_typed(&[
        (&format!("dd{consonants}dd"), &format!("đ{consonants}dd")),
        (&format!("dd{consonants} dd"), &format!("đ{consonants} đ")),
    ]);
}

#[test]
fn stays_fast_while_a_key_is_held() {
    let keys = "j".repeat(2000);
    let started_at = Instant::now();
    assert_eq!(typed(&keys), keys);
    assert!(started_at.elapsed() < Duration::from_secs(1));
}

#[test]
fn swaps_after_one_separator() {
    let mut field = TextField::default();
    field.type_keys("test ");
    field.swap();
    assert_eq!(field.text, "tét ");
    field.swap();
    assert_eq!(field.text, "test ");
    field.swap();
    field.type_keys("thooi,");
    field.swap();
    assert_eq!(field.text, "tét thooi,");
}

#[test]
fn swaps_a_word_the_spelling_check_refused() {
    let mut field = TextField::default();
    field.type_keys("kroong ");
    assert_eq!(field.text, "kroong ");
    field.swap();
    assert_eq!(field.text, "krông ");
    field.swap();
    assert_eq!(field.text, "kroong ");

    let mut field = TextField::default();
    field.type_keys("kroong");
    field.swap();
    field.type_keys("<gs ");
    assert_eq!(field.text, "krống ");
}

#[test]
fn keeps_a_swapped_vietnamese_word_at_the_separator() {
    let mut field = TextField::default();
    field.type_keys("test");
    field.swap();
    field.swap();
    field.type_keys(" ");
    assert_eq!(field.text, "tét ");
}

#[test]
fn uses_a_swapped_word_as_context() {
    let mut field = TextField::default();
    field.type_keys("been ");
    field.swap();
    field.type_keys("too ");
    assert_eq!(field.text, "been too ");
}

#[test]
fn has_nothing_to_swap() {
    for keys in [
        "",
        "deploy ",
        "to ",
        "tieengs  ",
        "tieengs\n",
        "tieengs\t",
        "tieengs <<<<<",
    ] {
        let mut field = TextField::default();
        field.type_keys(keys);
        assert_eq!(field.engine.swap_last_word(), None, "keys {keys:?}");
    }

    let mut field = TextField::default();
    field.type_keys("tieengs ");
    field.engine.reset();
    assert_eq!(field.engine.swap_last_word(), None);
}

#[test]
fn returns_the_smallest_edit() {
    let mut engine = Engine::new();
    for key in "tieen".chars().take(3) {
        assert_eq!(engine.letter(key), None);
    }
    let edit = engine.letter('e');
    assert_eq!(
        edit,
        Some(Edit {
            backspaces: 1,
            insert: "ê".to_string()
        })
    );
    assert_eq!(engine.letter('n'), None);
}

#[test]
fn types_common_vietnamese_words() {
    let words: Vec<&str> = COMMON_WORDS.split_whitespace().collect();
    assert!(words.len() >= 250);

    let mut failures = Vec::new();
    for word in words {
        for keys in usual_keys(word) {
            let text = typed(&format!("tieengs {keys} "));
            if text != format!("tiếng {word} ") {
                failures.push(format!("{keys} for {word} gave {text}"));
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
