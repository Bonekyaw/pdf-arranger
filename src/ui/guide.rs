//! Toolbar guide content (Burmese).

/// One toolbar control and its Burmese explanation.
pub struct GuideEntry {
    pub label: &'static str,
    pub description_my: &'static str,
}

/// All toolbar buttons currently shown in the app, with Burmese help text.
pub fn toolbar_guide_entries() -> &'static [GuideEntry] {
    &[
        GuideEntry {
            label: "Open",
            description_my: "PDF (သို့) ပုံဖိုင်များကို ရွေးပြီး လက်ရှိစာမျက်နှာများကို အစားထိုးဖွင့်သည်။",
        },
        GuideEntry {
            label: "Import",
            description_my: "PDF/ပုံများကို လက်ရှိစာရင်းအဆုံးသို့ ထပ်ထည့်သည် (ရှိပြီးသားစာမျက်နှာများ မပျက်ပါ)။",
        },
        GuideEntry {
            label: "Save",
            description_my: "လက်ရှိ grid အတိုင်း PDF သိမ်းသည် (Auto Arrange ပြီးနောက် ပြင်ထားသည်များ အပါအဝင်)။ သိမ်းပြီးရင် ထိုဖိုင်ကို ပြန်တင်သဖြင့် နောက်ထပ် ပြင်ဆင်ချက်များ နောက် Save တွင် ပါမည်။ လမ်းကြောင်း မရှိသေးပါက Save As ကဲ့သို့ မေးသည်။",
        },
        GuideEntry {
            label: "Save As",
            description_my: "Option 1 — High quality / Option 2 — Smaller file ရွေးပြီး သိမ်းသည်။ သိမ်းပြီးတိုင်း လက်ရှိ အခြေအနေကို အခြေခံ၍ ဆက်ပြင်နိုင်သည် — နောက် Save တွင် ပြင်ချက်များ ပါမည်။",
        },
        GuideEntry {
            label: "Export Sel",
            description_my: "ရွေးထားသော စာမျက်နှာများသာ သီးခြား PDF ဖိုင်အဖြစ် ထုတ်သည်။",
        },
        GuideEntry {
            label: "Undo",
            description_my: "နောက်ဆုံး ပြုလုပ်ချက်ကို ပြန်ဖျက်သည်။",
        },
        GuideEntry {
            label: "Redo",
            description_my: "Undo လုပ်ထားသော ပြုလုပ်ချက်ကို ပြန်လုပ်သည်။",
        },
        GuideEntry {
            label: "Cut",
            description_my: "ရွေးထားသော စာမျက်နှာများကို ဖြတ်ယူပြီး clipboard သို့ ထည့်သည် (စာရင်းမှ ပယ်ဖျက်သည်)။",
        },
        GuideEntry {
            label: "Copy",
            description_my: "ရွေးထားသော စာမျက်နှာများကို ကူးယူပြီး clipboard သို့ ထည့်သည်။",
        },
        GuideEntry {
            label: "Paste After",
            description_my: "clipboard ရှိ စာမျက်နှာများကို ရွေးထားသည့် အုပ်စု၏ နောက်တွင် ကပ်ထည့်သည်။",
        },
        GuideEntry {
            label: "Paste Before",
            description_my: "clipboard ရှိ စာမျက်နှာများကို ရွေးထားသည့် အုပ်စု၏ ရှေ့တွင် ကပ်ထည့်သည်။",
        },
        GuideEntry {
            label: "Delete",
            description_my: "ရွေးထားသော စာမျက်နှာများကို စာရင်းမှ ဖျက်သည်။",
        },
        GuideEntry {
            label: "Duplicate",
            description_my: "ရွေးထားသော စာမျက်နှာများကို မိတ္တူကူးပြီး ချက်ချင်းနောက်တွင် ထည့်သည်။",
        },
        GuideEntry {
            label: "Rot L",
            description_my: "ရွေးထားသော စာမျက်နှာများကို ဘယ်ဘက်သို့ ၉၀° လှည့်သည်။",
        },
        GuideEntry {
            label: "Rot R",
            description_my: "ရွေးထားသော စာမျက်နှာများကို ညာဘက်သို့ ၉၀° လှည့်သည်။",
        },
        GuideEntry {
            label: "Split Col",
            description_my: "ရွေးထားသော စာမျက်နှာကို ဒေါင်လိုက် (ကော်လံ) နှစ်ပိုင်းညီစွာ ခွဲသည်။ စာမျက်နှာ အရင်ရွေးမှ လုပ်နိုင်သည်။",
        },
        GuideEntry {
            label: "Split Row",
            description_my: "ရွေးထားသော စာမျက်နှာကို အလျားလိုက် (အတန်း) နှစ်ပိုင်းညီစွာ ခွဲသည်။ စာမျက်နှာ အရင်ရွေးမှ လုပ်နိုင်သည်။",
        },
        GuideEntry {
            label: "Split…",
            description_my: "ကော်လံ/အတန်း အရေအတွက် သတ်မှတ်ပြီး စာမျက်နှာခွဲရန် ဆွေးနွေးပေးသော ဝင်းဒိုးကို ဖွင့်သည်။",
        },
        GuideEntry {
            label: "Crop…",
            description_my: "ရွေးထားသော စာမျက်နှာများ၏ အနားများကို ဖြတ်တောက်သည်။ Left / Right / Top / Bottom % ကို သီးခြား ထည့်နိုင်သည် (− / + သို့မဟုတ် ကီးဘုတ်ဖြင့်)။",
        },
        GuideEntry {
            label: "Merge…",
            description_my: "ရွေးထားသော စာမျက်နှာနှစ်ရွက်+ ကို စာရွက်တစ်ရွက်တည်းပေါ် ပေါင်းသည်။ ဘေးချင်းယှဉ် (side by side — အလယ်တွင် ခေါက်ရန် gap) သို့မဟုတ် အပေါ်အောက် (stacked) ရွေးနိုင်သည်။",
        },
        GuideEntry {
            label: "Reverse",
            description_my: "စာမျက်နှာအားလုံး၏ အစဉ်ကို ပြောင်းပြန် လှန်သည်။",
        },
        GuideEntry {
            label: "Swap O/E",
            description_my: "မညီသော/ညီသော စာမျက်နှာများကို အတွဲလိုက် နေရာလဲသည် (၁↔၂၊ ၃↔၄ …)။",
        },
        GuideEntry {
            label: "Blank",
            description_my: "အလွတ်စာမျက်နှာ တစ်ရွက် ထည့်သည်။",
        },
        GuideEntry {
            label: "Zoom+",
            description_my: "စာမျက်နှာအကြည့် (thumbnail) ကို ချဲ့သည်။",
        },
        GuideEntry {
            label: "Zoom-",
            description_my: "စာမျက်နှာအကြည့် (thumbnail) ကို ချုံ့သည်။",
        },
        GuideEntry {
            label: "Booklet",
            description_my: "စာအုပ်ချုပ် (booklet) ပုံနှိပ်ရန် စာမျက်နှာအစဉ်ကို ပြန်စီသည်။",
        },
        GuideEntry {
            label: "Unbooklet",
            description_my: "Booklet အစဉ်ကို မူလ စာမျက်နှာအစဉ်သို့ ပြန်ပြောင်းသည်။",
        },
        GuideEntry {
            label: "Auto Arrange",
            description_my:
                "ပုံမှန် — Booklet Sheets (ပုံနှိပ်စာရွက်)။ Unbooklet Sheets — ပုံနှိပ်ဗားရှင်းကို မူလစာမျက်နှာအစဉ်သို့ ပြန်ပြောင်း။ Unbound Flip / L / R လည်း Load ဖြင့် ရွေးနိုင်သည်။ Run က ရလဒ်ကို အက်ပ်ထဲမှာ ပြသည် — စိတ်တိုင်းကျမှ Save / Save As။",
        },
        GuideEntry {
            label: "Help",
            description_my: "ဤလမ်းညွှန် (ခလုတ်တစ်ခုချင်းစီ၏ အသုံးပြုပုံ) ကို ဖွင့်/ပိတ်သည်။",
        },
    ]
}

/// Burmese explanations for controls inside the Auto Arrange modal.
pub fn auto_arrange_guide_entries() -> &'static [GuideEntry] {
    &[
        GuideEntry {
            label: "အလုပ်လုပ်ပုံ (Working Queue)",
            description_my:
                "ဖွင့်ထားသော စာမျက်နှာအားလုံးကို တန်းစီစာရင်း (queue) အဖြစ် ယူသည်။ တစ်ကြိမ်လျှင် Rule တစ်ခုက ရှေ့မှ စာမျက်နှာယူပြီး scratch တွင် စီမံသည်။ Emit = လက်ရှိနေရာ (current index) တွင် ထားသည်။ Defer = နောက်ဆုံးစာမျက်နှာ၏ နောက်သို့ ကူးထည့်သည် (paste)။ နောက်စာမျက်နှာမှ Defer ထပ်လုပ်ပါက အရင် Defer ထားပြီးသားများ၏ နောက်တွင် ဆက်ထည့်သည်။ Emit/Defer မလုပ်သော scratch ကို ပယ်ဖျက်သည်။ Unbound Flip တွင် deferred အဆုံးကို ပြန်လှန်သဖြင့် ၃၊၃၃၊၅၊၃၁ ကဲ့သို့ ရောမသွားဘဲ ရှေ့စာမျက်နှာများ အရင်၊ နောက်မှ ကျောဘက် အစဉ်အတိုင်း ရသည်။",
        },
        GuideEntry {
            label: "Rules (cycle order)",
            description_my:
                "ဘယ်ဘက်စာရင်းရှိ Rule N ခုကို စာမျက်နှာအားလုံးအပေါ် အစဉ်လိုက် လှည့်သုံးသည် — R1, R2, … RN, R1, R2, … queue ကုန်သည်အထိ။ ဥပမာ Rule ၂ ခု: စာမျက်နှာ ၁→R1, ၂→R2, ၃→R1, ၄→R2။ Rule ၃ ခု: R1,R2,R3,R1,…။ Unbound L/R သည် တမင် Rule တစ်ခုတည်း (စာမျက်နှာတိုင်း တူညီ)။ Cycle / p→rule ကြိုတင်ကြည့်ကို Rules ခေါင်းစဉ်အောက်တွင် ပြထားသည်။",
        },
        GuideEntry {
            label: "+ Rule / − Rule / Reset / ↑ ↓",
            description_my:
                "+ Rule — Rule အသစ်ထည့်သည်။ − Rule — ရွေးထားသော Rule ကို ဖျက်သည်။ Reset — လက်ရှိ Rule အားလုံးနှင့် Booklet/Unbooklet မုဒ်ကို ရှင်းသည်။ ↑ ↓ — ရွေးထားသော Rule ၏ အစဉ်ကို ရွှေ့သည်။",
        },
        GuideEntry {
            label: "Take 1 / Take 2",
            description_my:
                "ရွေးထားသော Rule တစ်ကြိမ်လျှင် queue ရှေ့မှ စာမျက်နှာ အရေအတွက်။ Take 1 က ပုံမှန်ဖြစ်သည်။ လိုအပ်သည်ထက် စာမျက်နှာ မလုံလောက်ပါက Run တစ်ခုလုံး ပယ်ဖျက်သည် (မူလစာမျက်နှာများ မပြောင်းပါ)။",
        },
        GuideEntry {
            label: "Steps",
            description_my:
                "ညာဘက်တွင် ရွေးထားသော Rule ၏ အဆင့်များ။ ↑ ↓ × ဖြင့် အစဉ်ပြောင်း/ဖျက်နိုင်သည်။ အဆင့်မရှိပါက ကျန် scratch ကို အလိုအလျောက် Emit လုပ်သည်။",
        },
        GuideEntry {
            label: "Rot L / Rot R / Rot 180",
            description_my:
                "scratch ရှိ စာမျက်နှာအားလုံးကို −၉၀° / +၉၀° / ၁၈၀° လှည့်သည်။",
        },
        GuideEntry {
            label: "Split Col / Split Row",
            description_my:
                "scratch စာမျက်နှာတစ်ခုချင်းကို ကော်လံ (ဒေါင်လိုက်) သို့မဟုတ် အတန်း (အလျားလိုက်) နှစ်ပိုင်းညီစွာ ခွဲသည်။ Rule မရှိသေးရင် ခလုတ်နှိပ်လိုက်ရုံဖြင့် Rule 1 အလိုအလျောက် ဖန်တီးသည်။ ခွဲပြီးသား အပိုင်းများက scratch ကို အစားထိုးသည် (#1 = ဘယ်/အပေါ်၊ #2 = ညာ/အောက်)။ စာသားဘေးတိုက်နေသော စကင်မှာ Split Col ပြီး Rot 90 ဖြင့် မတ်ရပ်အောင် လှည့်နိုင်သည်။",
        },
        GuideEntry {
            label: "Emit #1 / #2 · Defer #1 / #2",
            description_my:
                "Split Col ပြီး #1 = ဘယ်၊ #2 = ညာ။ နံပါတ်များသည် Rule တစ်ခုလုံးအတွက် တည်ငြိမ်သည် (Emit/Defer အစဉ်ကြောင့် မပြောင်း)။ Emit #n = ထိုအပိုင်းကို လက်ရှိနေရာတွင် ထားသည်။ Defer #n = ထိုအပိုင်းကို စာရွက်အဆုံး (နောက်ဆုံး index ၏ နောက်) သို့ ကူးထည့်သည်။ ဥပမာ: Defer #1 ပြီး Emit #2 — သို့မဟုတ် Emit #2 ပြီး Defer #1။ စာအုပ်မချုပ် စကင်အတွက် Unbound L / Unbound R သုံးပါ။",
        },
        GuideEntry {
            label: "Emit all / Defer all",
            description_my:
                "Emit all = scratch အားလုံးကို လက်ရှိနေရာတွင် ထားသည်။ Defer all = scratch အားလုံးကို နောက်ဆုံးစာမျက်နှာနောက်သို့ ကူးထည့်သည်။",
        },
        GuideEntry {
            label: "Idx− / Idx+ + Emit #",
            description_my:
                "#3 အထက် လိုအပ်မှ Idx ပြင်ပြီး Emit # / Defer # / Keep # / Delete # သုံးပါ။ ပုံမှန် #1/#2 အတွက် သီးခြားခလုတ်များသုံးရန် လုံလောက်သည်။",
        },
        GuideEntry {
            label: "Keep #",
            description_my:
                "scratch တွင် ရွေးထားသော နံပါတ်(#) များသာ ကျန်အောင် စစ်သည် (အစဉ်မပျက်)။",
        },
        GuideEntry {
            label: "Delete #",
            description_my: "scratch မှ ရွေးထားသော နံပါတ်(#) များကို ဖယ်ရှားသည်။",
        },
        GuideEntry {
            label: "Booklet Sheets (default)",
            description_my:
                "ပုံမှန် Auto Arrange — Booklet ခလုတ်ကဲ့သို့ စာမျက်နှာအစဉ်ပြန်စီပြီး၊ နှစ်ရွက်ချင်း ဘေးချင်းယှဉ် (side-by-side၊ အလယ် fold gap) ပေါင်းကာ ပုံနှိပ်စာရွက်များ ထုတ်သည်။ Run နှိပ်ရုံဖြင့် ရလဒ်ကို အက်ပ်ထဲမှာ ပြသည်။",
        },
        GuideEntry {
            label: "Unbooklet Sheets",
            description_my:
                "ပုံနှိပ်ဗားရှင်း (Booklet Sheets ထုတ်ပြီးသား) ကို ပြန်ဖြေသည် — စာရွက်တစ်ရွက်ချင်းကို ဘယ်/ညာ ခွဲပြီး Booklet အစဉ်ကို မူလ ဖတ်စဉ်သို့ ပြန်ပြောင်းသည်။ Print PDF ဖွင့် → Unbooklet Sheets → Run။",
        },
        GuideEntry {
            label: "Load Example / Unbound",
            description_my:
                "Load Example / Unbound Flip — စာရွက်မချုပ် စကင် (တစ်ရွက်ခြား ၁၈၀°) အတွက်။ Rule 1: Split→Emit #2→Defer #1။ Rule 2: Rot 180→Split→Emit #2→Defer #1။ ပြီးရင် deferred ကို ပြန်လှန်သည် → ၃၊၄၊၅… ပြီးမှ ကျောဘက်။ ၃၊၃၃၊၅၊၃၁ ပေါ်ပါက even rule က ကျောစာမျက်နှာကို Emit လုပ်နေသည် (Emit #1 မဟုတ်ဘဲ Emit #2 သုံးရန်)။ Unbound R/L — လှည့်ရန် မလိုသော စာရွက်တိုင်း တူညီသော Rule တစ်ခုတည်း။",
        },
        GuideEntry {
            label: "Save / သိမ်းထားသော စု",
            description_my:
                "Save — လက်ရှိ RuleSet ကို ကွန်ပျူတာတွင် သိမ်းသည် (အက်ပ်ပြန်ဖွင့်လျှင် ပြန်ပေါ်သည်)။ အောက်ခြေရှိ သိမ်းထားသော အမည်ကို နှိပ်၍ ပြန်တင်နိုင်သည်။ Delete Saved — လက်ရှိအမည်ဖြင့် သိမ်းထားသည်ကို ဖျက်သည်။",
        },
        GuideEntry {
            label: "Run on current PDF",
            description_my:
                "ဖွင့်ထားသော PDF ကို Rule များဖြင့် စီမံပြီး ရလဒ်ကို အက်ပ်ထဲမှာ ချက်ချင်း ပြသည် (ဖိုင်အသစ် မသိမ်းသေး)။ စိတ်တိုင်းကျမှ Save / Save As လုပ်ပါ။ မကြိုက်ပါက Undo။",
        },
        GuideEntry {
            label: "Cancel / Undo",
            description_my:
                "Cancel — ဝင်းဒိုးပိတ်သည် (စာမျက်နှာမပြောင်း)။ Run ပြီးနောက် Undo ဖြင့် မူလစာမျက်နှာစာရင်းကို တစ်ချက်တည်း ပြန်ရနိုင်သည်။",
        },
    ]
}
