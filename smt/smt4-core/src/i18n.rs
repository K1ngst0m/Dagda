//! Only host text carries a message ID. Guest names and user text stay literal.
//! The final separator allows a formatted numeric suffix without parsing it.
use std::{borrow::Cow, collections::HashMap, sync::LazyLock};

struct Message {
    id: &'static str,
    en: &'static str,
    ja: &'static str,
    zh: &'static str,
}

macro_rules! catalog {
    ($($id:ident => $en:literal, $ja:literal, $zh:literal;)+) => {
        $(#[allow(dead_code)] pub const $id:&str=concat!("\x1f",stringify!($id),"\x1e");)+
        const MESSAGES:&[Message]=&[$(Message{id:$id,en:$en,ja:$ja,zh:$zh},)+];
    }
}

// Legacy key names have no context. Keep the first ID for shared English
// labels. Callers that know the context use the corresponding ID directly.
pub fn binding(english: &str) -> &str {
    static IDS: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
        let mut ids = HashMap::new();
        for message in MESSAGES {
            ids.entry(message.en).or_insert(message.id);
        }
        ids
    });
    IDS.get(english).copied().unwrap_or(english)
}

pub struct Catalog {
    english_art: bool,
    values: HashMap<&'static str, String>,
    legacy: HashMap<String, String>,
}
impl Catalog {
    pub fn new(locale: &str, legacy: HashMap<String, String>) -> Self {
        let language = locale.split(['-', '_']).next().unwrap_or("en");
        let values = MESSAGES
            .iter()
            .map(|m| {
                let key = &m.id[1..m.id.len() - 1];
                let default = match language {
                    "zh" if !m.zh.is_empty() => m.zh,
                    "ja" if !m.ja.is_empty() => m.ja,
                    _ => m.en,
                };
                let value = legacy
                    .get(key)
                    .or_else(|| legacy.get(m.en))
                    .map(String::as_str)
                    .unwrap_or(default);
                (m.id, value.to_owned())
            })
            .collect();
        Self {
            values,
            legacy,
            english_art: !matches!(language, "ja" | "zh"),
        }
    }
    pub fn use_english_art(&self, key: &str) -> bool {
        self.english_art && !self.custom(key)
    }
    pub fn custom(&self, key: &str) -> bool {
        self.legacy.contains_key(key)
            || MESSAGES.iter().any(|m| {
                m.id == key
                    && (self.legacy.contains_key(m.en)
                        || self.legacy.contains_key(&key[1..key.len() - 1]))
            })
    }
    pub fn get<'a>(&'a self, s: &'a str) -> Cow<'a, str> {
        if let Some(v) = self.values.get(s) {
            return Cow::Borrowed(v);
        }
        if !s.contains('\x1f') {
            return Cow::Borrowed(self.legacy.get(s).map(String::as_str).unwrap_or(s));
        }
        let mut out = String::new();
        let mut tail = s;
        while let Some(pos) = tail.find('\x1f') {
            let Some(end) = tail[pos..].find('\x1e') else {
                break;
            };
            let id = &tail[pos..=pos + end];
            out.push_str(&tail[..pos]);
            out.push_str(self.values.get(id).map(String::as_str).unwrap_or(id));
            tail = &tail[pos + end + 1..];
        }
        out.push_str(tail);
        Cow::Owned(out)
    }
}

catalog! {
    IV_SYSTEM_SETTINGS => "System Settings", "システム設定", "系统设置";
    IV_GAME_PAUSED => "Game paused", "ポーズ中", "已暂停";
    IV_BACK_TO_SETTINGS => "Back to settings", "設定に戻る", "返回设置";
    IV_VOICE_LANGUAGE => "Voice language", "音声言語", "语音语言";
    IV_HD_TEXTURES => "HD textures", "HD テクスチャ", "高清贴图";
    IV_BUTTON_ICONS => "Button icons", "ボタン表示", "按键图标";
    IV_INSTALL_MOD => "Install mod", "MODをインストール", "安装模组";
    IV_MOD_PACKAGES => "Mod packages", "MODパッケージ", "模组包";
    IV_PS_NORMAL => "PS normal", "PS 通常", "PS 通常";
    IV_PS_FLIPPED => "PS flipped", "PS 入れ替え", "PS 交换";
    IV_DEFAULT => "Default", "デフォルト", "原版";
    IV_INSTALLED => "Installed", "インストール済み", "已安装";
    IV_NOT_INSTALLED => "Not installed", "未インストール", "未安装";
    IV_FOLLOW_LAUNCHER => "Follow launcher", "ランチャーに合わせる", "跟随启动器";
    IV_3D_RESOLUTION => "3D resolution", "3D 解像度", "3D 分辨率";
    IV_CONTROLS => "Controls", "操作方法", "操作";
    IV_CONTROL_BINDINGS => "Control bindings", "キー設定", "按键设置";
    IV_SHOW_CONTROLS => "Show controls", "操作表示", "显示操作";
    IV_TOUCH_SCREEN => "Touch screen", "タッチ画面", "触屏";
    IV_SETTINGS => "Settings", "設定", "设置";
    IV_VOLUME => "Volume", "音量", "音量";
    IV_DISPLAY => "Display", "画面表示", "显示";
    IV_WINDOWED => "Windowed", "ウィンドウ", "窗口";
    IV_CHANGES_TAKE_EFFECT_ON_THE => "Changes take effect on the next launch.", "次回の起動時に設定を適用します。", "下次启动时应用设置。";
    IV_TURN_PACKAGES_ON_OR_OFF => "Turn packages on or off. Apply to restart.", "MODを選択し、適用して再起動します。", "选择要启用的模组，应用后重启游戏。";
    IV_CHOOSE_THE_INTERFACE_LANGUAGE_RESTART => "Choose the interface language. Restart to apply.", "表示言語を選択して再起動します。", "选择界面语言，重启后生效。";
    IV_OTHER_LANGUAGES_REQUIRE_A_MATCHING => "Other languages require a matching game text package.", "他の言語には対応する言語パックが必要です。", "其他语言需要对应的游戏文本包。";
    IV_INSTALL_AND_MANAGE_PACKS_HERE => "Install and manage packs here. Enable HD textures separately.", "パックを管理します。HD テクスチャを有効にしてください。", "安装和管理贴图包。请另行开启高清贴图。";
    IV_JAPANESE_VOICES_AND_MOVIES_REQUIRE => "Japanese voices and movies require Undub.", "日本語音声とムービーには Undub が必要です。", "日语语音和动画需要 Undub。";
    IV_USE_THE_SMT_IV_HD => "Use the selected texture pack. Restart to apply changes.", "テクスチャパックを使用します。次回起動時に適用します。", "使用贴图包，下次启动时生效。";
    IV_NORMAL_CONFIRMS_WITH_CIRCLE_FLIPPED => "Normal confirms with Circle, flipped with Cross. Restart to apply.", "通常は O で決定、入れ替えは X で決定します。", "通常模式用 O 确定，交换模式用 X 确定。重启后生效。";
    IV_CHOOSE_A_MOD_ZIP_UNDUB => "Choose a mod ZIP, Undub or PlayStation button archive.", "MOD ZIP、Undub、PS ボタンを選択してください。", "选择模组 ZIP、Undub 或 PS 按键包。";
    IV_INSTALL_MODS_OR_CHOOSE_VOICES => "Install mods or choose voices, textures and button icons.", "MOD、音声、テクスチャ、ボタン表示を設定します。", "安装模组或设置语音、贴图和按键图标。";
    IV_SAVE_SETTINGS_AND_RETURN_TO => "Save settings and return to the game.", "設定を保存してゲームに戻ります。", "保存设置并返回游戏。";
    IV_ENTER_SELECT_ESC_BACK => "Enter   Select      Esc   Back", "Enter   決定      Esc   戻る", "回车   选择      Esc   返回";

    BOOK_OLD => "Old", "登録済み", "原记录";
    REGISTER_ALL => "Register all", "一括登録", "全部登记";
    REGISTERED_DATA => "Registered data", "登録データ", "已登记数据";
    ALL_DEMONS => "All Demons", "全悪魔", "全部恶魔";
    REGISTERED => "Registered", "登録済み", "已登记";
    SUMMON_COST => "Summon cost", "召喚費用", "召唤费用";
    GEAR_SWORD => "Sword", "剣", "剑";
    GEAR_BULLET => "Bullet", "弾丸", "子弹";
    GEAR_HEAD => "Head", "頭", "头部";
    GEAR_BODY => "Body", "上半身", "身体";
    GEAR_ACCESSORY => "Acc.", "装飾", "饰品";
    FIRST_SLOT => "1st", "先頭", "首位";
    FUSION_LIMIT => "Fusion limit", "合体上限", "合体等级上限";
    FOLLOW_VOICE => "Match voice", "ボイスに合わせる", "跟随语音";
    LANGUAGE_EN => "English", "英語", "英语";
    LANGUAGE_JA => "Japanese", "日本語", "日语";
    LANGUAGE_ZH_HANS => "Simplified Chinese", "簡体字中国語", "简体中文";
    LANGUAGE_KO => "Korean", "韓国語", "韩语";
    LANGUAGE_DE => "German", "ドイツ語", "德语";
    LANGUAGE_FR => "French", "フランス語", "法语";
    LANGUAGE_ES => "Spanish", "スペイン語", "西班牙语";
    LANGUAGE_IT => "Italian", "イタリア語", "意大利语";
    PACKAGE_REQUIRED => "Install a matching text package or select English.", "対応する言語パックを導入するか英語を選択してください。", "请安装对应语言包或选择英语。";
    DONOR_FORMAT => "Unrecognized Japanese donor format. Choose a CIA, 3DS or CCI file.", "ファイル形式を認識できません。日本版の CIA・3DS・CCI ファイルを選んでください。", "无法识别日版文件格式。请选择 CIA、3DS 或 CCI 文件。";
    DONOR_ENCRYPTED => "Choose a decrypted Japanese base game.", "復号済みの日本版本編を選んでください。", "请选择已解密的日版游戏本篇。";
    DONOR_DAMAGED => "The Japanese game is incomplete or damaged.", "日本版のゲームデータが不足しているか、破損しています。", "日版游戏数据不完整或已损坏。";
    BASE_DAMAGED => "The USA v2 game is incomplete or modified.", "北米版 v2 のゲームデータが不足しているか、変更されています。", "美版 v2 游戏数据不完整或已被修改。";
    DONOR_READ => "Cannot read Japanese donor", "日本版ファイルを読み込めません", "无法读取日版游戏文件";
    DONOR_WRONG_SLOT => "Use the Japanese game with --jp-donor and the USA v2 game with --game", "日本版は --jp-donor、美版 v2 は --game で指定してください。", "请用 --jp-donor 指定日版，用 --game 指定美版 v2。";
    KEY_ESCAPE => "Escape", "Esc", "Esc";
    KEY_TAB => "Tab", "Tab", "Tab";
    KEY_BACKSPACE => "Backspace", "後退キー", "退格";
    KEY_DELETE => "Delete", "削除", "删除";
    KEY_LSHIFT => "Left Shift", "左 Shift", "左 Shift";
    KEY_RSHIFT => "Right Shift", "右 Shift", "右 Shift";
    KEY_LCTRL => "Left Ctrl", "左 Ctrl", "左 Ctrl";
    KEY_RCTRL => "Right Ctrl", "右 Ctrl", "右 Ctrl";
    CHANGED_SKILL => "Changed skill", "変化後のスキル", "变化后的技能";
    SAFE_MODE => "Unavailable in safe mode", "セーフモードでは使用できません", "安全模式下不可用";
    ANALYZE => "ANALYZE", "分析", "分析";
    ACCESSORY => "Accessory", "アクセサリ", "饰品";
    ACTIVATING => "Activating...", "起動中…", "正在启动…";
    ACTIVE => "Active", "進行中", "进行中";
    ADD_ON_CONTENT => "Add-On Content", "追加コンテンツ", "追加内容";
    ADJUST => "Adjust", "調整", "调整";
    AFFINITY => "Affinity", "適性", "适性";
    AG => "Ag", "速", "速";
    ALL => "All", "すべて", "全部";
    ALL_ITEMS => "All Items", "全アイテム", "全部道具";
    ALL_FILES => "All files", "すべてのファイル", "所有文件";
    ALLOT => "Allot", "割り振り", "分配";
    ALMIGHTY => "Almighty", "万能", "万能";
    AMMO => "Ammo", "弾丸", "弹药";
    ANALYZE_LABEL => "Analyze", "アナライズ", "分析";
    APP_POINTS => "App Points", "アプリポイント", "应用点数";
    APPLY_AND_RESTART => "Apply and restart", "適用して再起動", "应用并重启";
    APPLY_MODS_AND_RESTART => "Apply mods and restart", "MODを適用して再起動", "应用模组并重启";
    APPLY_MODS_PROMPT => "Apply mods?", "MODを適用しますか？", "要应用模组吗？";
    APPRAISAL => "Appraisal", "鑑定", "鉴定";
    ARMOR => "Armor", "防具", "防具";
    ASPECT_RATIO => "Aspect ratio", "画面比率", "画面比例";
    HIT_CRITICAL => "Critical!", "クリティカル！", "暴击！";
    HIT_WEAK => "Weak!", "弱点！", "弱点！";
    HIT_BLOCK => "Block!", "無効！", "无效！";
    HIT_SMIRK => "Smirk!", "ニヤリ！", "得意！";
    HIT_MISS => "Miss!", "ミス！", "未命中！";
    ASSIST => "Assist", "アシスト", "支援";
    ATTACK => "Attack", "攻撃", "攻击";
    AUDIO_SETTINGS => "Audio Settings", "サウンド設定", "声音设置";
    AUTO => "Auto", "オート", "自动";
    STOP_AUTO => "Stop Auto", "オート解除", "取消自动";
    AUTO_ITEM => "Auto-Item", "自動アイテム", "自动使用道具";
    AUTO_LIFE_AID => "Auto-Life Aid", "勝利の小息吹", "胜利小息吹";
    AUTO_MANA_AID => "Auto-Mana Aid", "勝利の小チャクラ", "胜利小查克拉";
    BGM_VOLUME => "BGM Volume", "BGM音量", "音乐音量";
    BACK => "Back", "戻る", "返回";
    BACK_UP_SAVE_FILES => "Back up save files", "セーブデータをバックアップ", "备份存档";
    BACKGROUND => "Background", "背景", "背景";
    BACKSPACE_DELETE => "Backspace   Delete", "Backspace   削除", "Backspace   删除";
    BACKUP_IS_MISSING_OR_DAMAGED => "Backup is missing or damaged", "バックアップが見つからないか破損しています", "备份丢失或已损坏";
    BASIC_FUSION => "Basic fusion", "通常合体", "普通合体";
    BOUGHT => "Bought", "取得済", "已购买";
    BUY => "Buy", "購入", "购买";
    CHAOS => "CHAOS", "カオス", "混沌";
    CAMERA => "Camera", "カメラ", "视角";
    CAMP => "Camp", "キャンプ", "营地";
    CANCEL => "Cancel", "キャンセル", "取消";
    CANNOT_READ_BACKUPS => "Cannot read backups", "バックアップを読み込めません", "无法读取备份";
    CARD => "Card", "カード", "卡带";
    CASTER => "Caster", "使用者", "使用者";
    CATHEDRAL_OF_SHADOWS => "Cathedral of Shadows", "邪教の館", "邪教之馆";
    CHALLENGE_QUESTS => "Challenge quests", "チャレンジクエスト", "挑战任务";
    CHANGE_SKILL_ORDER => "Change Skill Order", "スキルの並べ替え", "调整技能顺序";
    CHANGE_BUTTONS => "Change buttons", "ボタン設定", "修改按键";
    CHANGE_KEYS => "Change keys", "キー設定", "修改按键";
    CHANGE_SKILLS => "Change skills", "スキル変更", "更换技能";
    OVERWRITE_SLOT => "Overwrite slot", "上書き先", "覆盖存档";
    CHOOSE_A_SLOT_TO_SAVE_YOUR_PROGRESS => "Choose a slot to save your progress.", "セーブ先を選んでください。", "请选择存档位置。";
    CHOOSE_ANOTHER_GAME_FILE => "Choose another game file", "別のゲームファイルを選ぶ", "选择其他游戏文件";
    CHOOSE_FILE => "Choose file", "ファイルを選ぶ", "选择文件";
    CIRCLE => "Circle", "丸", "圆圈";
    CLOSE => "Close", "閉じる", "关闭";
    COMPENDIUM => "Compendium", "悪魔全書", "恶魔全书";
    CLEAR_DATA => "Clear Data", "クリアデータ", "通关存档";
    CONFIRM => "Confirm", "決定", "确定";
    CONTROLLER => "Controller", "コントローラー", "手柄";
    COULD_NOT_BACK_UP_SAVES => "Could not back up saves", "バックアップに失敗しました", "存档备份失败";
    COULD_NOT_LOAD_MODS => "Could not load mods", "MODを読み込めません", "无法加载模组";
    COULD_NOT_WRITE_SETTINGS => "Could not write settings", "設定を保存できません", "无法保存设置";
    CREATE => "Create", "作成", "创建";
    CROSS => "Cross", "バツ", "叉号";
    CURRENT => "Current", "現在", "当前";
    DDS_AND_STREETPASS_REQUIRE_NINTENDO => "DDS and StreetPass require Nintendo 3DS services.", "DDSとすれちがい通信にはニンテンドー3DSのサービスが必要です。", "DDS 和擦肩通信需要 Nintendo 3DS 服务。";
    DARK => "Dark", "呪殺", "咒杀";
    DATABASE => "Database", "データベース", "数据库";
    DEMON => "Demon", "悪魔", "恶魔";
    DEMON_DATA => "Demon data", "悪魔情報", "恶魔资料";
    DIFFICULTY => "Difficulty", "難易度", "难度";
    DISCARD_CHANGES => "Discard changes", "変更を破棄", "放弃更改";
    DISMISS => "Dismiss", "別れる", "遣返";
    DON_T_SPECIFY => "Don't specify", "指定なし", "不限";
    DONE => "Done", "完了", "已完成";
    DOWN => "Down", "下", "下";
    DX => "Dx", "技", "技";
    EDIT_CARD => "Edit card", "カード編集", "编辑卡片";
    EFFECTS => "Effects", "効果", "效果";
    ELEC => "Elec", "電撃", "电击";
    EMPTY => "Empty", "空き", "空";
    END => "End", "終了", "结束";
    ENTER => "Enter", "Enter", "回车";
    ENTER_CONFIRM => "Enter    Confirm", "Enter    決定", "回车    确定";
    ENTER_SELECT_F1_RESUME => "Enter   Select        F1   Resume", "Enter   決定        F1   再開", "回车   选择        F1   继续";
    ENTER_TOGGLE_PACKAGE_ESC_DISCARD => "Enter   Toggle package        Esc   Discard changes", "Enter   有効／無効        Esc   変更を破棄", "回车   启用或停用模组        Esc   放弃更改";
    ENTER_A_NAME => "Enter a name", "名前を入力", "输入姓名";
    ENTRY => "Entry", "登録", "登记";
    EQUIP => "Equip", "装備", "装备";
    EQUIPMENT => "Equipment", "装備", "装备";
    EXIT => "Exit", "終了", "退出";
    EXTRA => "Extra", "サブ操作", "辅助操作";
    FFWD => "FFWD", "早送り", "快进";
    FILE_PICKER_DISCONNECTED => "File picker disconnected", "ファイル選択が中断されました", "文件选择器已断开";
    FIRE => "Fire", "火炎", "火炎";
    FIX_THE_PROFILE_ON_DISK_AND_RESTART => "Fix the profile on disk and restart.", "設定ファイルを修正し、再起動してください。", "请修复配置文件后重启。";
    FLEE => "Flee", "逃走", "逃跑";
    FLOOR_UP => "Floor +", "上の階", "上一层";
    FLOOR_DOWN => "Floor −", "下の階", "下一层";
    FORCE => "Force", "衝撃", "冲击";
    DISPLAY_PRESET => "Display preset", "表示プリセット", "画面预设";
    NATIVE_HD => "Native HD", "ネイティブ HD", "纯净高清";
    HANDHELD_LCD => "Handheld LCD", "携帯機液晶", "掌机点阵";
    RETRO_CRT => "Retro CRT", "レトロ CRT", "复古彩监";
    CUSTOM_FILTER => "Custom", "カスタム", "高级自定义";
    FILTER_STYLE => "Filter", "フィルター", "滤镜";
    LCD_STYLE => "LCD3x", "LCD3x", "LCD3x";
    CRT_STYLE => "CRT-Hyllian", "CRT-Hyllian", "CRT-Hyllian";
    UI_SCALE_HINT => "Left / Right   Adjust size     Resume to see changes", "左右でサイズ調整   ゲーム再開時に適用", "左右调节大小，返回游戏后生效";
    UI_SCALE => "Single-screen UI size", "シングル画面のUIサイズ", "单屏 UI 大小";
    SHARPNESS => "Sharpness", "シャープネス", "锐化强度";
    FILTER_GAIN => "Brightness compensation", "明るさ補正", "亮度补偿";
    SCENE_LAYER => "Scene and background", "シーンと背景", "场景与背景";
    ACTOR_LAYER => "Characters and demons", "キャラクターと悪魔", "角色与恶魔";
    UI_LAYER => "UI and text", "UI と文字", "UI 与文字";
    GAME_SPEED => "Fast-forward", "ゲームの早送り", "游戏加速";
    MULTIPLIER => "Speed", "速度", "加速倍率";
    SPEED_HOLD => "Hold", "押している間", "按住";
    SPEED_TOGGLE => "Toggle", "押すたびに切替", "按一次切换";
    RIGHT_TRIGGER => "Right trigger (RT / R2)", "右トリガー (RT / R2)", "右扳机 (RT / R2)";
    SPEED_MODE => "Activation", "操作方法", "触发方式";
    SPEED_HINT => "Left Shift activates fast-forward. Settings restore normal speed.", "左 Shift で早送り。設定を開くと通常の速度に戻ります", "左 Shift 可加速，打开设置会恢复正常速度";
    TRIGGER_HINT => "Assign fast-forward to the right trigger in place of ZR.", "右トリガーを ZR から早送りに変更できます", "右扳机可从 ZR 改为加速";
    TRIGGER_OFF => "To enable fast-forward, change RT / R2 from ZR to Fast-forward.", "RT / R2 を ZR から早送りに変更すると使えます", "将右扳机 RT / R2 从 ZR 改为加速即可使用";
    TRIGGER_HOLD => "Hold RT / R2 to fast-forward. Release to return to normal.", "RT / R2 を押している間だけ早送りします", "按住 RT / R2 加速，松开恢复正常速度";
    TRIGGER_TOGGLE => "Press RT / R2 to fast-forward. Press again to stop.", "RT / R2 を押すたびに早送りを切り替えます", "按下 RT / R2 加速，再按一次恢复正常速度";
    FRAME_INTERPOLATION => "Frame interpolation", "フレーム補間", "补帧";
    FULLSCREEN => "Fullscreen", "フルスクリーン", "全屏";
    FUNDRAISE => "Fundraise", "ファンド", "筹款";
    MACCA => "Macca", "マッカ", "魔币";
    FUSE => "Fuse", "合体", "合体";
    FLYNN => "Flynn", "フリン", "弗林";
    FUSION => "Fusion", "合体", "合体";
    FUSION_ERROR => "Fusion Error", "合体事故", "合体事故";
    FUSION_SEARCH => "Fusion search", "検索合体", "搜索合体";
    FUSION_SKILLS => "Fusion skills", "合体スキル", "合体技能";
    GAME_TEXT => "Game text", "ゲーム内テキスト", "游戏文本";
    GO_BACK => "Go back", "戻る", "返回";
    GOAL => "Goal", "目的地", "目的地";
    GROUND => "Ground", "地上", "地面";
    GUN => "Gun", "銃", "枪";
    HAVE => "Have", "所持", "持有";
    HEADGEAR => "Headgear", "頭部", "头部";
    HEALING => "Healing", "回復", "回复";
    HIDE_TEXT => "Hide text", "文字を隠す", "隐藏文字";
    HOW_TO => "How to", "操作方法", "操作说明";
    HUNTER_APPS => "Hunter Apps", "ハンターアプリ", "猎人应用";
    ITEM => "ITEM", "アイテム", "道具";
    ICE => "Ice", "氷結", "冰冻";
    IMAGE => "Image", "画像", "图片";
    IMPORT_SMTIV_SAVE => "Import SMTIV Save", "前作データ引継ぎ", "继承前作存档";
    INBOX => "Inbox", "受信箱", "收件箱";
    INFO => "Info", "詳細", "详情";
    INHERITING => "Inheriting", "継承中", "继承中";
    INTERNET => "Internet", "インターネット", "网络";
    ITEM_LABEL => "Item", "アイテム", "道具";
    ITEMS => "Items", "アイテム", "道具";
    ITS_SKILLS_ARE_UNKNOWN => "Its skills are unknown.", "スキルは不明です。", "技能未知。";
    JAPANESE_DONOR => "Japanese donor", "日本版ゲームファイル", "日版游戏文件";
    KO => "KO", "戦闘不能", "无法战斗";
    KEY_ITEMS => "Key items", "貴重品", "重要物品";
    KEYBOARD => "Keyboard", "キーボード", "键盘";
    LAW => "LAW", "ロウ", "秩序";
    LANGUAGES => "Languages", "言語設定", "语言设置";
    LAYER => "Layer", "階層", "楼层";
    LEARNABLE => "Learnable", "習得可能", "可学习";
    LEFT => "Left", "左", "左";
    LEFT_RIGHT => "Left / Right", "左右", "左右";
    LEFT_RIGHT_ADJUST_ENTER_MUTE => "Left / Right   Adjust       Enter   Mute", "左右   調整       Enter   ミュート", "左右   调节       回车   静音";
    LEFT_RIGHT_ADJUST_X_RESET => "Left / Right   Adjust       X   Reset", "左右   調整       X   初期化", "左右   调节       X   重置";
    LEGS => "Legs", "脚部", "腿部";
    LIGHT => "Light", "破魔", "破魔";
    LOAD => "Load", "ロード", "读取";
    LOAD_GAME => "Load Game", "ロード", "读取存档";
    LOAD_A_PROFILE_TOML_WITH => "Install a mod in Easy Setup or load a profile.toml.", "Easy Setup で Mod を追加するか profile.toml を読み込んでください。", "请在 Easy Setup 中安装模组或加载 profile.toml。";
    LOADING => "Loading…", "ロード中…", "读取中…";
    LU => "Lu", "運", "运";
    MAX => "MAX", "最大", "最大";
    MA => "Ma", "魔", "魔";
    MAIN => "Main", "メイン", "主要";
    MAIN_QUESTS => "Main quests", "メインクエスト", "主线任务";
    MAP => "Map", "マップ", "地图";
    MAPPER => "Mapper", "マッパー", "地图";
    DESTINATION => "Destination", "移動先", "目的地";
    MAPPER_DESTINATION_UNKNOWN => "Mapper Destination Unknown", "目的地不明", "目的地未知";
    MASTER_VOLUME => "Master volume", "全体音量", "主音量";
    MENU => "Menu", "メニュー", "菜单";
    MESSAGE => "Message", "メッセージ", "消息";
    MIDO => "Mido", "ミドー", "米多";
    MOD_PROFILE => "Mod profile", "MOD構成", "模组配置";
    MOD_VERIFICATION_FAILED => "Mod verification failed", "MODの検証に失敗しました", "模组验证失败";
    TEXTURE_PACKS => "Texture Packs", "テクスチャパック", "贴图包";
    PACK_CATEGORIES => "Texture Categories", "テクスチャの種類", "贴图分类";
    PACK_DEMONS => "Demon Artwork", "悪魔イラスト", "仲魔立绘";
    PACK_PORTRAITS => "Character Portraits", "キャラクター立ち絵", "角色立绘";
    PACK_BACKGROUNDS => "Backgrounds", "背景", "背景";
    PACK_MODELS => "3D Models", "3D モデル", "3D 模型";
    PACK_FONTS => "Fonts", "フォント", "字体";
    PACK_UI => "Interface", "インターフェース", "界面";
    PACK_OTHER => "Other Textures", "その他のテクスチャ", "其他贴图";
    PACK_DEFAULTS => "Restore Recommended Settings", "推奨設定に戻す", "恢复推荐设置";
    PACK_INSTALL => "Install Texture Pack", "パックを追加", "安装贴图包";
    PACK_REPLACE => "Update Texture Pack", "パックを更新", "更新贴图包";
    PACK_REMOVE => "Uninstall", "削除", "卸载";
    PACK_REMOVE_ASK => "Uninstall this pack?", "このパックを削除しますか？", "卸载此贴图包？";
    PACK_REMOVE_RESTART => "Uninstall and restart", "削除して再起動", "卸载并重启";
    PACK_PROMPT => "Install and enable?", "追加して有効にしますか？", "安装并启用贴图包？";
    PACK_UPDATE_ASK => "Replace this pack?", "このパックを更新しますか？", "更新此贴图包？";
    PACK_ZIP => "Choose ZIP", "ZIP を選択", "选择 ZIP 压缩包";
    PACK_FOLDER => "Choose Folder", "フォルダーを選択", "选择文件夹";
    PACK_ACTIVE => "Enabled", "有効", "启用";
    PACK_PREWARM => "Load on first draw", "初回描画時に読み込む", "首次显示前加载";
    PACK_PROGRESS => "Reading textures", "読み込み中", "正在读取贴图";
    PACK_COUNT => "Selected", "選択中", "已选";
    PACK_INDEXED => "Indexed", "登録済み", "已索引";
    PACK_LOADED => "Loaded", "読込済み", "已加载";
    PACK_PICK => "Select a ZIP or folder, or drop it on the window.", "ZIP かフォルダーを選択するか、画面にドロップしてください。", "选择 ZIP 或文件夹，也可直接拖入窗口。";
    PACK_HELP => "One pack can be active at a time.", "有効にできるパックは一つです。", "一次可启用一个贴图包。";
    PACK_PREWARM_HELP => "Wait for each new texture before showing it.", "最初の表示前に各テクスチャの読み込みを待ちます。", "首次显示时等待贴图加载完成，避免短暂显示原图。";
    PACK_ERROR => "Could not import textures", "読み込みに失敗しました", "贴图导入失败";
    PACK_EXISTING => "Already installed", "インストール済み", "已安装";
    PACK_NO_FILES => "No compatible texture PNGs found", "対応する PNG がありません", "未找到兼容的 PNG 贴图";
    PACK_BAD_ID => "This pack is for a different game", "他のゲーム用のパックです", "贴图包的游戏 ID 不匹配";
    PACK_CHANGE => "Apply texture changes?", "変更を適用しますか？", "应用贴图更改？";
    PACK_PENDING => "Apply or discard your other changes first.", "他の変更を適用または破棄してください。", "请先应用或放弃其他更改。";
    MODS => "Mods", "MOD", "模组";
    MOVE => "Move", "移動", "移动";
    MOVE_BACK => "Move back", "後退", "后退";
    MOVE_FORWARD => "Move forward", "前進", "前进";
    MOVE_LEFT => "Move left", "左へ移動", "向左移动";
    MOVE_RIGHT => "Move right", "右へ移動", "向右移动";
    MOVIES => "Movies", "ムービー", "过场动画";
    MUTE => "Mute", "ミュート", "静音";
    MUTED => "Muted", "ミュート中", "已静音";
    NEUTRAL => "NEUTRAL", "ニュートラル", "中立";
    NEW => "NEW", "新着", "新增";
    NEW_IMAGE => "NEW    Image", "新着    画像", "新增    图片";
    NAME => "Name", "名前", "姓名";
    NAMES => "Names", "名前", "姓名";
    NEW_LABEL => "New", "新規", "新建";
    NEW_GAME => "New Game", "ニューゲーム", "开始新游戏";
    NEW_SKILL => "New skill", "新スキル", "新技能";
    NEWER_BACKUPS => "Newer backups", "新しいバックアップ", "较新的备份";
    NEXT => "Next", "次へ", "下一步";
    NEXT_PAGE => "Next page", "次のページ", "下一页";
    NO_DATA => "No Data", "データなし", "无数据";
    NO_PACKAGES => "No packages", "パッケージなし", "无模组";
    NO_SAVES_AVAILABLE => "No saves available", "セーブデータがありません", "没有存档";
    NO_SAVES_TO_BACK_UP_YET => "No saves to back up yet", "バックアップするデータがありません", "暂无可备份的存档";
    NONE => "None", "なし", "无";
    NOTE => "Note", "メモ", "笔记";
    NOTES => "Notes", "メモ", "笔记";
    OK => "OK", "決定", "确定";
    OBTAINED => "Obtained", "入手", "获得";
    OFF => "Off", "オフ", "关";
    OLDER_BACKUPS => "Older backups", "古いバックアップ", "较早的备份";
    ON => "On", "オン", "开";
    OPTIONS => "Options", "オプション", "选项";
    ORDER => "Order", "並び順", "顺序";
    OTHER => "Other", "その他", "其他";
    PC_INTERFACE => "PC interface", "PC画面の言語", "PC 界面";
    PC_SETTINGS => "PC settings", "PC設定", "PC 设置";
    PACKAGES_FOR_NEXT_LAUNCH => "Packages for next launch", "次回起動時のパッケージ", "下次启动时启用的模组";
    PARENT_SKILLS => "Parent skills", "素材のスキル", "素材技能";
    PARTNER => "Partner", "パートナー", "搭档";
    PARTY => "Party", "パーティ", "队伍";
    LOST => "Lost", "行方不明", "失踪";
    PENDING => "Pending", "適用待ち", "待应用";
    PHYS => "Phys", "物理", "物理";
    PLAY_LOG => "Play Log", "プレイ記録", "游戏记录";
    PLEROMA => "Pleroma", "プレロマ", "强化";
    POSE => "Pose", "ポーズ", "姿势";
    POSITION => "Position", "現在地", "定位";
    PRESS_A_KEY_OR_BUTTON_ESC_CANCELS => "Press a key or button. Esc cancels.", "キーまたはボタンを押してください。Escで取消。", "请按下键盘或手柄按键。按 Esc 取消。";
    PREV => "Prev", "前へ", "上一步";
    PREVIEW_UNAVAILABLE => "Preview unavailable", "プレビュー不可", "无法预览";
    PREVIOUS_PAGE => "Previous page", "前のページ", "上一页";
    SALE_VALUE => "Value", "売値", "卖价";
    PRICE => "Price", "価格", "价格";
    PROFILE => "Profile", "プロフィール", "个人资料";
    PROFILE_CHANGED_ON_DISK_REOPEN => "Profile changed on disk. Reopen the game first.", "設定ファイルが変更されました。再起動してください。", "配置文件已更改，请重新启动游戏。";
    QUESTS => "Quests", "クエスト", "任务";
    QUIT => "Quit", "終了", "退出";
    QUIT_GAME => "Quit game", "ゲームを終了", "退出游戏";
    QUIT_GAME_PROMPT => "Quit game?", "ゲームを終了しますか？", "要退出游戏吗？";
    QUIT_WITHOUT_SAVING => "Quit without saving", "セーブせず終了", "不保存并退出";
    RANKINGS => "Rankings", "ランキング", "排名";
    READING_SAVE_FILES => "Reading save files…", "セーブデータを確認中…", "正在检查存档…";
    READING => "Reading…", "読み込み中…", "读取中…";
    RECEIVED_CARDS => "Received cards", "受信カード", "收到的卡片";
    RECOMMENDED => "Recommended", "おすすめ", "推荐";
    RECOMMENDATIONS => "Recs.", "おすすめ", "推荐";
    RECORDS => "Records", "記録", "记录";
    REGISTER => "Register", "登録", "登记";
    RELICS => "Relics", "遺物", "遗物";
    REMAINING => "Remaining", "残り", "剩余";
    RESERVED_KEY => "Reserved key", "使用できないキーです", "此键已被系统占用";
    RESET => "Reset", "リセット", "重置";
    RESET_BINDINGS => "Reset bindings", "割り当てを初期化", "重置按键";
    RESOLUTION => "Resolution", "解像度", "分辨率";
    RESTART_GAME => "Restart game", "ゲームを再起動", "重启游戏";
    RESTART_GAME_TO_APPLY => "Restart game to apply", "再起動して適用", "重启游戏后生效";
    RESTART_GAME_PROMPT => "Restart game?", "ゲームを再起動しますか？", "要重启游戏吗？";
    RESTART_WITHOUT_SAVING => "Restart without saving", "セーブせず再起動", "不保存并重启";
    RESTARTING_DISCARDS_UNSAVED_PROGRESS => "Restarting discards unsaved progress.", "再起動すると未保存の進行状況が失われます。", "重启会丢失尚未保存的进度。";
    RESTORE_AND_RESTART => "Restore and restart", "復元して再起動", "恢复并重启";
    RESTORE_BACKUP_PROMPT => "Restore backup?", "バックアップを復元しますか？", "要恢复备份吗？";
    RESULTS => "Results", "戦闘結果", "战斗结果";
    FUSION_RESULTS => "Results", "検索結果", "检索结果";
    RESUME => "Resume", "再開", "继续游戏";
    RESUME_TO_FINISH_FILE_ACCESS => "Resume to finish file access before quitting.", "再開してファイル操作の完了を待ってから終了してください。", "请先继续游戏，等待文件读写完成后再退出。";
    RETRY_PROFILE => "Retry profile", "設定を再読み込み", "重新加载配置";
    RETURN => "Return", "Enter", "回车";
    REVIEW_PACKAGES => "Review packages", "パッケージを確認", "检查模组";
    RIGHT => "Right", "右", "右";
    RUN_SEARCH => "Run search", "検索開始", "开始搜索";
    SE_VOLUME => "SE Volume", "効果音", "音效音量";
    SKILL => "SKILL", "スキル", "技能";
    SMT_IV_SAVE_BONUSES_REQUIRE => "SMT IV save bonuses require the original 3DS transfer.", "前作の引き継ぎ特典には3DS本体での転送が必要です。", "前作存档奖励需要通过原版 3DS 转移数据。";
    STATUS => "STATUS", "ステータス", "状态";
    SAVE => "Save", "セーブ", "保存";
    IMPORT_SAVES => "Import saves", "セーブデータを取り込む", "导入存档";
    PREVIEW_SAVES => "Preview saves", "セーブデータを確認", "预览存档";
    NEXT_SOURCE => "Next profile", "次のユーザー", "下一个用户";
    CHOOSE_SAVE_FOLDER => "Choose emulator folder", "エミュレーターのフォルダーを選択", "选择模拟器目录";
    PICK_SDMC => "Choose sdmc or the USA game's save folder", "sdmc または北米版のセーブフォルダーを選択", "请选择 sdmc 或美版游戏的原始存档目录";
    BAD_SOURCE => "No valid USA saves, or a file is damaged", "北米版のデータがないか、破損しています", "未找到有效美版存档，或文件已损坏";
    SOURCE_CHANGED => "Source changed. Preview again.", "データが変わりました。再度確認してください", "来源有变化，请重新预览";
    REPLACE_SAVES => "Replace all five slots?", "全5スロットを上書きしますか？", "要替换全部五个存档槽吗？";
    IMPORT_WARNING => "Local saves will be backed up. Unsaved progress will be lost.", "現在のセーブはバックアップされ、未保存の進行は失われます", "将自动备份本地存档，未保存的进度将丢失";
    IMPORT_AND_RESTART => "Import and restart", "取り込んで再起動", "导入并重启";
    SAVE_BACKUPS => "Save backups", "セーブデータのバックアップ", "存档备份";
    SAVED_FILES_BACKED_UP => "Saved files backed up", "バックアップしました", "已备份存档";
    SAVES_MADE_WITH_MODS_MAY => "Saves made with mods may require the same packages.", "MOD使用時のセーブデータには同じ構成が必要な場合があります。", "使用模组时保存的存档可能需要相同的模组。";
    SCOUT => "Scout", "スカウト", "招募";
    SELECT => "Select", "選択", "选择";
    SELECT_A_DATE_TO_RESTORE => "Select a date to restore all saved slots and extra data.", "全スロットと追加データを復元する日時を選んでください。", "选择备份日期以恢复所有存档及扩展数据。";
    SELECT_SKILL_TO_FORGET => "Select skill to forget", "忘れるスキルを選択", "选择要遗忘的技能";
    SELL => "Sell", "売却", "出售";
    SET_MAIN => "Set main", "メインに設定", "设为主要任务";
    SHARE => "Share", "共有", "分享";
    SHOOT => "Shoot", "銃撃", "射击";
    SKILL_LABEL => "Skill", "スキル", "技能";
    SKILL_ORDER => "Skill order", "スキル順", "技能顺序";
    SKILLS => "Skills", "スキル", "技能";
    SKIP => "Skip", "スキップ", "跳过";
    SKIPPED => "Skipped", "無効", "已跳过";
    SORT => "Sort", "並べ替え", "排序";
    SOUND => "Sound", "サウンド", "声音";
    SPACE => "Space", "スペース", "空格";
    SPECIAL => "Special", "特殊", "特殊";
    SPECIAL_FUSION => "Special fusion", "特殊合体", "特殊合体";
    SPECIFY_ONE_INPUT_RECORDING => "Specify one input recording", "入力記録を一つ指定してください", "请选择一份输入记录";
    SQUARE => "Square", "四角", "方框";
    ST => "St", "力", "力";
    START => "Start", "スタート", "开始";
    START_WITHOUT_MODS => "Start without mods", "MODなしで起動", "禁用模组启动";
    STATUS_LABEL => "Status", "ステータス", "状态";
    STATUS_AILMENT => "Status Ailment", "状態異常", "异常状态";
    STOCK => "Stock", "ストック", "后备";
    STREETPASS => "StreetPass", "すれちがい通信", "擦肩通信";
    STREETPASS_SETTINGS => "StreetPass settings", "すれちがい通信設定", "擦肩通信设置";
    STRENGTHEN => "Strengthen", "強化", "强化";
    SUMMON => "Summon", "召喚", "召唤";
    SWAP => "Swap", "入れ替え", "交换";
    SWITCH => "Switch", "切替", "切换";
    SYSTEM => "System", "システム", "系统";
    TALK => "TALK", "会話", "交谈";
    TARGET => "TARGET", "対象", "目标";
    TALK_LABEL => "Talk", "会話", "交谈";
    TAP_RAPIDLY => "Tap rapidly", "連打", "连按";
    THANKS => "Thanks", "お礼", "谢礼";
    DLC_FORMAT => "Choose a USA DLC CIA, separate from the base game.", "北米版の追加コンテンツCIAを選んでください。", "请选择美版 DLC 的 CIA 文件，本体需单独选择。";
    DLC_REGION => "This DLC is for another game or region. Use USA 0004008C0019A200.", "対象外のDLCです。北米版 0004008C0019A200 を選んでください。", "游戏或地区不符，请使用美版 0004008C0019A200。";
    DLC_ENCRYPTED => "This DLC is encrypted. Choose a decrypted CIA.", "暗号化されています。復号済みのCIAを選んでください。", "DLC 仍有加密内容，请选择已解密的 CIA。";
    DLC_MISSING => "Cannot open the DLC file. Choose it again.", "DLCファイルを開けません。選び直してください。", "无法打开 DLC 文件，请重新选择。";
    DLC_DAMAGED => "Damaged or unreadable DLC. Check the CIA file.", "追加コンテンツを読み込めません。CIAを確認してください。", "DLC 内容损坏或无法读取，请检查 CIA 文件。";
    DLC_EMPTY => "No add-ons in this CIA.", "追加コンテンツがありません。", "此 CIA 中没有可用的追加内容。";
    DLC_RECOVER => "Starting without DLC. Use Add-On Content to choose the file again.", "DLCなしで起動します。追加コンテンツから選び直してください。", "将仅启动本体。请在标题菜单的追加内容中重新选择文件。";
    DLC_CHOOSE => "Choose CIA", "CIAを選択", "选择 CIA";
    DLC_REPLACE => "Change CIA", "CIAを変更", "更换 CIA";
    DLC_REMOVE => "Disconnect", "解除", "断开关联";
    DLC_CLEAR => "Restart without DLC? Your CIA and saves will stay in place.", "DLCなしで再起動しますか？CIAとセーブデータは残ります。", "仅启动本体？原 CIA 和存档都会保留。";
    DLC_COUNT => "Add-ons detected by game", "認識された追加コンテンツ", "游戏已识别的追加内容";
    DLC_NONE => "No add-ons connected", "追加コンテンツ未設定", "尚未关联追加内容";
    DLC_FILE => "Choose a decrypted USA DLC CIA for offline play. The 3DS shop is unavailable.", "北米版の復号済みDLC CIAを指定してください。ショップは利用できません。", "请选择已解密的美版 DLC CIA 供离线使用。3DS 商店不可用。";
    DLC_HELP => "Check Challenge Quests and your Inbox as you progress.", "進行に応じてチャレンジクエストと受信箱を確認してください。", "随剧情推进，可在挑战任务和收件箱中查看追加内容。";
    DLC_RESTART => "Selecting a file restarts the game. Keep the CIA in place.", "選択すると再起動します。CIAは移動しないでください。", "选择文件后游戏会重启。请保留 CIA 在原位置。";
    DLC_SETUP => "Manage this file in RecompLauncher → Easy Setup.", "RecompLauncher の Easy Setup で変更できます。", "请在 RecompLauncher 的 Easy Setup 中管理文件。";
    DLC_SAFE => "Exit safe mode to change add-ons.", "変更するにはセーフモードを終了してください。", "请退出安全模式再更改追加内容。";
    THERE_IS_NO_SAVED_GAME_IN_THIS_SLOT => "There is no saved game in this slot.", "このスロットにセーブデータはありません。", "该位置没有存档。";
    THIS_PORT_CANNOT_READ_A => "This port cannot read a second Game Card.", "この移植版では別のゲームカードを読み込めません。", "移植版无法读取另一张游戏卡。";
    THIS_SAVE_FILE_IS_UNAVAILABLE => "This save file is unavailable.", "このセーブデータは使用できません。", "此存档不可用。";
    THIS_SESSION => "This session", "今回のみ", "仅本次";
    TITLE => "Title", "タイトル", "标题";
    TOGGLE_PACKAGE => "Toggle package", "有効／無効", "切换模组";
    TOKYO => "Tokyo", "東京", "东京";
    TRADE => "Trade", "交換", "交易";
    TRIANGLE => "Triangle", "三角", "三角";
    TUTORIALS => "Tutorials", "チュートリアル", "教程";
    UNAVAILABLE => "Unavailable", "利用不可", "不可用";
    UNAVAILABLE_DURING_FILE_ACCESS_OR => "Unavailable during file access or replay", "ファイル操作中とリプレイ中は使用できません", "文件读写或回放期间不可用";
    UNAVAILABLE_DURING_REPLAY => "Unavailable during replay", "リプレイ中は使用できません", "回放期间不可用";
    UNKNOWN_DATE => "Unknown date", "日時不明", "日期未知";
    UNSAVED_PROGRESS_WILL_BE_LOST => "Unsaved progress will be lost.", "未保存の進行状況が失われます。", "尚未保存的进度将会丢失。";
    UNSAVED_PROGRESS_WILL_BE_LOST_LABEL => "Unsaved progress will be lost. Current files will be backed up.", "未保存の進行状況は失われます。現在のデータはバックアップされます。", "尚未保存的进度将会丢失。当前存档将自动备份。";
    UP => "Up", "上", "上";
    USE_SKILLS => "Use skills", "スキル使用", "使用技能";
    USER => "User", "使用者", "使用者";
    VIEW => "View", "表示", "查看";
    VOICE => "Voice", "ボイス", "语音";
    VOICE_VOLUME => "Voice Volume", "ボイス音量", "语音音量";
    WAIT_UNTIL_FILE_ACCESS_FINISHES => "Wait until file access finishes", "ファイル操作が終わるまでお待ちください", "请等待文件读写完成";
    WEAKEN => "Weaken", "弱体", "弱化";
    WEAPON => "Weapon", "武器", "武器";
    ZOOM => "Zoom", "ズーム", "缩放";
    BRIEF => "Brief", "概要", "概要";
    AREA => "Area", "エリア", "区域";
    COMBINE => "Combine", "合体", "合体";
    POWER => "Power", "威力", "威力";
    PWR => "Pwr", "威力", "威力";
    CHOOSE_A_JAPANESE_DONOR_FILE_FIRST => "Choose Japanese FINAL in Easy Setup or Languages first", "Easy Setup または言語設定で日本版 FINAL を選択してください", "请先在 Easy Setup 或语言设置中选择日版 FINAL";
    EXPECTED_A_DECRYPTED_JAPANESE_BASE => "Expected a decrypted Japanese base game (CTR-P-BG4J)", "復号済みの日本版本編（CTR-P-BG4J）が必要です", "需要已解密的日版游戏本篇（CTR-P-BG4J）";
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn built_in_menus_have_glyphs_without_system_cjk_fonts() {
        use ab_glyph::{Font, FontRef};
        let font =
            FontRef::try_from_slice(include_bytes!("../../../vendor/menu-font.ttf")).unwrap();
        for m in MESSAGES {
            for ch in [m.en, m.ja, m.zh]
                .into_iter()
                .flat_map(str::chars)
                .filter(|c| !c.is_ascii())
            {
                let glyph = font.glyph_id(ch);
                assert_ne!(glyph.0, 0, "{ch} in {} needs scripts/subset-font.py", m.en);
                if !ch.is_whitespace() {
                    assert!(font.outline(glyph).is_some(), "No outline for {ch}");
                }
            }
        }
    }
    #[test]
    fn results_use_the_screen_context_even_when_english_labels_match() {
        assert_eq!(binding("Results"), RESULTS);
        for (locale, battle, fusion) in [
            ("en", "Results", "Results"),
            ("ja", "戦闘結果", "検索結果"),
            ("zh-Hans", "战斗结果", "检索结果"),
        ] {
            let catalog = Catalog::new(locale, Default::default());
            assert_eq!(catalog.get(RESULTS), battle);
            assert_eq!(
                catalog.get(&format!("{FUSION_RESULTS} 3")),
                format!("{fusion} 3")
            );
        }
        let overrides = Catalog::new(
            "ja",
            HashMap::from([
                ("Results".into(), "Legacy".into()),
                ("FUSION_RESULTS".into(), "Matches".into()),
            ]),
        );
        assert_eq!(overrides.get(RESULTS), "Legacy");
        assert_eq!(overrides.get(FUSION_RESULTS), "Matches");
    }

    #[test]
    fn locale_fallback_preserves_guest_names_and_old_overrides() {
        for (locale, value) in [
            ("zh-Hans", "返回"),
            ("zh", "返回"),
            ("ja-JP", "戻る"),
            ("de", "Back"),
        ] {
            let catalog = Catalog::new(locale, Default::default());
            assert_eq!(catalog.get(BACK), value);
            assert_eq!(catalog.get("Back"), "Back");
            assert_eq!(catalog.get(&format!("{BACK} 3")), format!("{value} 3"));
            assert_eq!(catalog.values.len(), MESSAGES.len());
            for m in MESSAGES {
                assert!(!m.en.is_empty() && !m.ja.is_empty() && !m.zh.is_empty());
            }
        }
        let old = Catalog::new(
            "ja",
            HashMap::from([("Load Game".into(), "Continue".into())]),
        );
        assert_eq!(old.get(LOAD_GAME), "Continue");
        assert!(!old.use_english_art(PARTNER));
        let en = Catalog::new("en-US", HashMap::from([("Partner".into(), "Ally".into())]));
        assert!(!en.use_english_art(PARTNER));
        assert!(en.use_english_art(EMPTY));
    }
}

pub fn language(code: &str) -> String {
    match code {
        "auto" => FOLLOW_VOICE,
        "en" => LANGUAGE_EN,
        "ja" => LANGUAGE_JA,
        "zh-Hans" => LANGUAGE_ZH_HANS,
        "ko" => LANGUAGE_KO,
        "fr" => LANGUAGE_FR,
        "de" => LANGUAGE_DE,
        "it" => LANGUAGE_IT,
        "es" => LANGUAGE_ES,
        _ => code,
    }
    .to_owned()
}

pub fn error_line(line: &str) -> String {
    if let Some((head, reason)) = line.split_once(": ") {
        format!("{}  {reason}", binding(head))
    } else {
        binding(line).to_owned()
    }
}

pub fn area(kind: u16, sub: u16) -> String {
    format!("{AREA} {kind:03} / {sub:02}")
}
pub fn compendium(percent: u32, title: &str) -> String {
    format!("{COMPENDIUM}    {percent}%   /   {title}")
}
pub fn skill(id: u16) -> String {
    format!("{SKILL} {id}")
}
pub fn power(amount: u16, quantity: u16) -> String {
    format!("{PWR} {amount}    ×{quantity}")
}
pub fn app_points(points: u32) -> String {
    format!("{HUNTER_APPS}    {points} AP")
}
pub fn fusion_search(level: u16) -> String {
    format!("{FUSION_SEARCH}    Lv. {level}")
}
