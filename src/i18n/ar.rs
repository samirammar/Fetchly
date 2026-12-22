//! Arabic dictionary for every user-visible UI string (T-602).
//!
//! The `text` match is exhaustive over [`MessageKey`], so a key without an
//! Arabic translation is a compile error. Technical terms (`yt-dlp`, `FFmpeg`,
//! `M4A`, `MP4`, `Fetchly`, `PATH`, `UTC`, YouTube) stay untranslated.

use super::MessageKey;

pub(super) const fn text(key: MessageKey) -> &'static str {
    use MessageKey::*;
    match key {
        // Shared error catalog (T-405 stable message keys).
        ErrInvalidInput => "الطلب غير صالح.",
        ErrInvalidUrl => "هذا الرابط ليس رابط يوتيوب مدعومًا.",
        ErrNotFound => "لم يتم العثور على هذا العنصر.",
        ErrVideoUnavailable => "هذا الفيديو غير متاح.",
        ErrVideoPrivate => "هذا الفيديو خاص. سجّل الدخول بحساب YouTube مصرّح له لمشاهدته أو تنزيله.",
        ErrVideoDeleted => "تم حذف هذا الفيديو.",
        ErrGeoBlocked => "هذا الفيديو غير متاح في منطقتك.",
        ErrLiveUnsupported => "لا يمكن تنزيل البث المباشر في هذا الإصدار.",
        ErrPlaylistEmpty => "لا تحتوي قائمة التشغيل هذه على أي عناصر.",
        ErrPlaylistUnavailable => "قائمة التشغيل هذه غير متاحة.",
        ErrNetwork => "تعذّر الوصول إلى يوتيوب.",
        ErrEngineTimeout => "استغرق التنزيل وقتًا طويلًا.",
        ErrCanceled => "تم إلغاء الطلب.",
        ErrEngineNotInstalled => "yt-dlp غير مثبّت أو غير مُهيّأ.",
        ErrFfmpegNotInstalled => "FFmpeg غير مثبّت أو غير مُهيّأ.",
        ErrEngineNotExecutable => "تعذّر تشغيل محرك التنزيل.",
        ErrEngineProcessFailed => "توقف محرك التنزيل بشكل غير متوقع.",
        ErrEngineParseError => "تعذّرت قراءة مخرجات المحرك.",
        ErrEngineIoError => "تعذّر بدء تشغيل محرك التنزيل.",
        ErrYoutubeSignInRequired => {
            "يتطلب YouTube تسجيل الدخول للوصول إلى هذا المحتوى. سجّل الدخول بحساب مصرّح له لمشاهدته أو تنزيله."
        }
        ErrDiskFull => "لا توجد مساحة كافية على القرص.",
        ErrPermissionDenied => "تم رفض الوصول إلى الملف أو المجلد.",
        ErrFileExists => "يوجد ملف بهذا الاسم بالفعل.",
        ErrPathOutsideRoot => "مسار الوجهة غير مسموح به.",
        ErrDuplicateDownload => "هذا الفيديو قيد التنزيل أو محفوظ بالفعل.",
        ErrInvalidStateTransition => "هذا الإجراء غير مسموح به لهذه المهمة.",
        ErrDatabaseError => "تعذّر تحديث قائمة التنزيلات.",
        ErrSettingsInvalid => "الإعدادات غير صالحة.",
        ErrInternal => "حدث خطأ ما.",

        // Shared suggested actions (T-405 stable action keys).
        ActionFixInput => "تحقق من البيانات المُدخلة أو الإعدادات وحاول مرة أخرى.",
        ActionRefresh => "حدّث قائمة التنزيلات وحاول مرة أخرى.",
        ActionTryAnotherVideo => {
            "جرّب فيديو أو قائمة تشغيل عامة أخرى، أو سجّل الدخول بحساب YouTube مصرّح له لمشاهدة المحتوى الخاص المسموح لك به أو تنزيله. لا يُدعم تجاوز القيود."
        }
        ActionWaitForCompletion => {
            "يمكنك مشاهدة البث المباشر في المشغّل. حاول مرة أخرى بعد انتهاء البث."
        }
        ActionCheckConnection => "تحقق من اتصالك بالإنترنت وحاول مرة أخرى.",
        ActionRetry => "حاول مرة أخرى.",
        ActionOpenSettings => {
            "افتح الإعدادات لتثبيت yt-dlp أو FFmpeg أو ضبطهما. لتنزيل الفيديو بدون FFmpeg يمكنك أيضًا اختيار صوت فقط (M4A)."
        }
        ActionTryLater => {
            "سجّل الدخول بحساب YouTube مصرّح له لمشاهدة المحتوى الخاص المسموح لك به أو تنزيله، أو حاول مرة أخرى لاحقًا مع محتوى عام. لا يُدعم تجاوز القيود."
        }
        ActionFreeSpace => "فرّغ مساحة على القرص وحاول مرة أخرى.",
        ActionCheckPermissions => "تحقق من أذونات المجلد وحاول مرة أخرى.",
        ActionChangeDestination => "اختر وجهة مختلفة في الإعدادات ثم حاول مرة أخرى.",
        ActionOpenDownloads => "افتح التنزيلات لعرض التقدم.",
        DownloadFailedGeneric => "فشل التنزيل.",

        // Shared / common controls.
        CommonWorking => "جارٍ العمل",
        CommonLoading => "جارٍ التحميل",
        CommonDismissMessage => "إغلاق الرسالة",
        CommonClose => "إغلاق",
        CommonCancel => "إلغاء",
        CommonRetry => "إعادة المحاولة",
        CommonDismiss => "إغلاق",
        CommonProgress => "التقدم",
        CommonOpen => "فتح",
        CommonOpenDownloads => "فتح التنزيلات",
        CommonOpenSettings => "فتح الإعدادات",
        CommonOpenWatch => "فتح المشاهدة",
        UnitByte => "بايت",
        UnitKilobyte => "ك.ب",
        UnitMegabyte => "م.ب",
        UnitGigabyte => "ج.ب",
        UnitPerSecond => "ث",
        UnitSeconds => "ث",
        UnitMinutes => "د",
        UnitHours => "س",

        // Shell and routing.
        ShellBrandHomeAria => "الصفحة الرئيسية لـ Fetchly",
        ShellPrimaryNavAria => "التنقل الرئيسي",
        ShellSidebarAccountConnectedNote => {
            "يمكنك مشاهدة وتنزيل المحتوى الخاص والمحتوى الذي يتطلب انتساب والمحتوى العام."
        }
        ShellSidebarAccountSignedOutNote => {
            "سجّل الدخول لمشاهدة وتنزيل المحتوى الخاص أو المحتوى الذي يتطلب انتساب."
        }
        ShellSidebarAccountSignOut => "تسجيل الخروج",
        ShellLoadingSettings => "جارٍ تحميل الإعدادات",
        ShellThemeGroupAria => "المظهر",
        ShellThemeSystem => "النظام",
        ShellThemeLight => "فاتح",
        ShellThemeDark => "داكن",
        ShellLanguageGroupAria => "اللغة",
        LanguageNameEnglish => "English",
        LanguageNameArabic => "العربية",
        ShellSettingsUnavailable => "الإعدادات المحفوظة غير متاحة",
        ShellPreferenceNotSaved => "لم يتم حفظ التفضيل",
        NavHome => "الرئيسية",
        NavWatch => "المشاهدة",
        NavPlaylist => "قائمة التشغيل",
        NavDownloads => "التنزيلات",
        NavLibrary => "المكتبة",
        NavSettings => "الإعدادات",
        NavAbout => "حول",
        RouteHomeDescription => "ابحث في يوتيوب أو افتح رابط يوتيوب ملصقًا.",
        RouteWatchDescription => {
            "شاهد فيديو من يوتيوب عبر المشغّل الرسمي المضمّن ونزّله بالجودة التي تختارها."
        }
        RoutePlaylistDescription => {
            "تصفّح عناصر قائمة التشغيل وحدّد العناصر وعاين ما سيُنزّل وابدأ تنزيل قائمة التشغيل."
        }
        RouteDownloadsDescription => {
            "تابع التنزيلات النشطة وأوقف المهام مؤقتًا أو استأنفها وألغِ النقل وأعد محاولة الفاشلة."
        }
        RouteLibraryDescription => {
            "تصفّح التنزيلات المكتملة وابحث وصفِّ حسب قائمة التشغيل واستخدم إجراءات الملفات الآمنة."
        }
        RouteSettingsDescription => {
            "اضبط التنزيلات والجودة الافتراضية والتزامن والإشعارات ومسارات المحركات الخارجية واللغة والمظهر."
        }
        RouteAboutDescription => {
            "إصدار التطبيق وحالة المحركات واختصارات لوحة المفاتيح والمستندات المحلية والتشخيصات الآمنة للخصوصية."
        }
        AboutEyebrow => "Fetchly · حول",

        // Common fallbacks.
        UntitledVideo => "فيديو بلا عنوان",
        UnknownChannel => "قناة غير معروفة",
        UntitledPlaylist => "قائمة تشغيل بلا عنوان",
        UntitledEntry => "عنصر بلا عنوان",

        // Home and search.
        HomeTitle => "شاهد أو ابحث في يوتيوب",
        HomeDescription => {
            "الصق رابط فيديو أو قائمة تشغيل من يوتيوب، أو ابحث في يوتيوب للعثور على ما تشاهده."
        }
        HomeSearchSectionAria => "البحث في يوتيوب أو فتح رابط",
        HomeInputLabel => "رابط يوتيوب أو بحث",
        HomeInputPlaceholder => "الصق رابط يوتيوب أو ابحث في يوتيوب",
        HomeInputHintEmpty => "الصق رابطًا من youtube.com أو youtu.be، أو اكتب كلمات للبحث.",
        HomeInputHintUrl => "تم اكتشاف رابط. يتحقق Fetchly منه قبل فتح المشاهدة أو قائمة التشغيل.",
        HomeInputHintSearch => "تم اكتشاف عبارة بحث. أرسلها للبحث في يوتيوب.",
        HomeSubmitGo => "اذهب",
        HomeSubmitOpen => "فتح",
        HomeSubmitSearch => "بحث",
        HomeSubmitChecking => "جارٍ التحقق...",
        HomeEmptyInputError => "أدخل رابط يوتيوب أو عبارة بحث أولًا.",
        HomeInvalidUrlError => {
            "هذا الرابط ليس رابط يوتيوب مدعومًا. الصق رابطًا من youtube.com أو youtu.be."
        }
        HomeResultsSectionAria => "البحث في يوتيوب والنتائج",
        HomeIdleTitle => "ابحث في يوتيوب أو الصق رابطًا",
        HomeIdleDescription => {
            "اكتب كلمات للبحث في يوتيوب، أو الصق رابط فيديو أو قائمة تشغيل لفتحه مباشرة."
        }
        HomeCancelSearch => "إلغاء البحث",
        HomeNoResultsTitle => "لا توجد نتائج",
        SearchErrorTitleInvalidInput => "تعذّر استخدام هذا البحث.",
        SearchErrorTitleInvalidUrl => "هذا الرابط ليس رابط يوتيوب مدعومًا.",
        SearchErrorTitleNetwork => "تعذّر الوصول إلى يوتيوب.",
        SearchErrorTitleTimeout => "استغرق البحث في يوتيوب وقتًا طويلًا.",
        SearchErrorTitleCanceled => "تم إلغاء البحث.",
        SearchErrorTitleEngineNotInstalled => "yt-dlp غير مثبّت أو غير مُهيّأ.",
        SearchErrorTitleEngineNotExecutable => "تعذّر تشغيل محرك البحث.",
        SearchErrorTitleEngineProcessFailed => "توقف البحث بشكل غير متوقع.",
        SearchErrorTitleEngineParseError => "تعذّرت قراءة نتائج البحث.",
        SearchErrorTitleEngineIoError => "تعذّر بدء تشغيل محرك البحث.",
        SearchErrorTitleSignIn => "يتطلب يوتيوب تسجيل الدخول لهذا البحث.",
        SearchErrorTitleInternal => "حدث خطأ ما.",
        SearchErrorTitleGeneric => "تعذّر البحث في يوتيوب.",
        SearchErrorGuidanceInvalidInput => "تحقق من عبارة البحث (حتى 200 حرف) وحاول مرة أخرى.",
        SearchErrorGuidanceInvalidUrl => "الصق رابطًا من youtube.com أو youtu.be.",
        SearchErrorGuidanceNetwork => "تحقق من اتصالك بالإنترنت وحاول مرة أخرى.",
        SearchErrorGuidanceRetry => "حاول مرة أخرى.",
        SearchErrorGuidanceEngineNotInstalled => "ثبّت yt-dlp أو حدّد مساره في الإعدادات.",
        SearchErrorGuidanceEngineNotExecutable => "تحقق من مسار المحرك في الإعدادات.",
        SearchErrorGuidanceSignIn => {
            "تسجيل الدخول يتيح الوصول إلى المحتوى الخاص المصرّح لك به؛ جرّب بحثًا آخر."
        }
        SearchResultsAria => "نتائج البحث",
        SearchResultWatch => "مشاهدة",
        HomeQuickLinksAria => "روابط سريعة",
        HomeQuickLinksTitle => "روابط سريعة",
        HomeQuickDownloadsDesc => "تابع قائمة التنزيلات والتقدم وإجراءات المهام.",
        HomeQuickLibraryDesc => "تصفّح التنزيلات المكتملة وشغّلها محليًا.",

        // Watch and video info.
        WatchEmptyInputError => "أدخل أولًا رابط فيديو أو قائمة تشغيل من يوتيوب.",
        WatchDurationNotAvailable => "غير متاح",
        WatchStatusAvailable => "متاح",
        WatchStatusLiveNow => "بث مباشر الآن",
        WatchStatusScheduled => "مجدول",
        WatchStatusUnavailable => "غير متاح",
        WatchNoticeLive => {
            "هذا البث مباشر. يمكنك مشاهدته هنا، لكن لا يمكن تنزيل البث المباشر في هذا الإصدار."
        }
        WatchNoticeScheduled => "لم يبدأ هذا العرض الأول أو الحدث المباشر بعد. عُد عندما يصبح متاحًا.",
        WatchNoticeUnavailable => {
            "هذا الفيديو خاص أو محذوف أو غير متاح لسبب آخر. إذا كان محتوى خاصًا تمت مشاركته معك، فسجّل الدخول بحساب YouTube مصرّح له لمشاهدته أو تنزيله."
        }
        WatchDownloadDisabledNoFormats => "لم يتم الإبلاغ عن أي صيغ قابلة للتنزيل لهذا الفيديو.",
        WatchDownloadDisabledNotWired => "التنزيل غير متاح لهذا الفيديو حاليًا.",
        WatchNoQualitiesReported => "لم يتم الإبلاغ عن جودات فيديو",
        WatchAudioOnlyAvailable => "صوت فقط M4A متاح",
        WatchAudioOnlyUnavailable => "صوت فقط M4A غير متاح",
        WatchMuxingNote => "بعض جودات الفيديو تدمج مساري الفيديو والصوت المنفصلين باستخدام FFmpeg.",
        WatchInvalidVideoLinkError => "هذا الرابط لا يشير إلى فيديو يوتيوب صالح.",
        WatchInvalidPlaylistLinkError => "هذا الرابط لا يشير إلى قائمة تشغيل يوتيوب صالحة.",
        WatchLoadingInfo => "جارٍ تحميل معلومات الفيديو",
        WatchDurationLabel => "المدة",
        WatchQualitiesLabel => "جودات الفيديو",
        WatchAudioLabel => "الصوت",
        WatchOpenOnYouTube => "فتح في يوتيوب",
        WatchCouldntOpenYouTube => "تعذّر فتح يوتيوب",
        WatchEmptySectionAria => "لم يتم تحديد فيديو",
        WatchEmptyTitle => "افتح فيديو من يوتيوب",
        WatchEmptyDescription => {
            "الصق رابط يوتيوب أعلاه لبدء المشاهدة. سيظهر المشغّل الرسمي المضمّن وتفاصيل الفيديو هنا."
        }
        WatchPlayerSectionAria => "مشغّل الفيديو",
        WatchInfoSectionAria => "معلومات الفيديو",
        WatchActionsSectionAria => "إجراءات الفيديو",
        WatchPageTitle => "شاهد فيديو",
        WatchPageDescription => "الصق رابط يوتيوب لمشاهدة فيديو وتنزيله بالجودة التي تختارها.",
        WatchUrlSectionAria => "فتح رابط يوتيوب",
        WatchUrlLabel => "رابط فيديو أو قائمة تشغيل من يوتيوب",
        WatchUrlHint => {
            "الصق رابطًا من youtube.com أو youtu.be. تحتفظ روابط قوائم التشغيل بسياق القائمة."
        }
        WatchDownloadUnavailableUntilLoaded => "التنزيل غير متاح حتى تُحمَّل معلومات الفيديو.",
        WatchDownloadLabel => "تنزيل",

        // Quality picker (T-304/T-307/T-403).
        QualityLabelBest => "الأفضل المتاح",
        QualityLabel1080 => "1080p",
        QualityLabel720 => "720p",
        QualityLabel480 => "480p",
        QualityLabel360 => "360p",
        QualityLabelAudio => "صوت فقط (M4A)",
        PresetBest => "الأفضل المتاح",
        PresetUpTo1080 => "حتى 1080p",
        PresetUpTo720 => "حتى 720p",
        PresetUpTo480 => "حتى 480p",
        PresetUpTo360 => "حتى 360p",
        PresetAudioOnly => "صوت فقط (M4A)",
        QualityHeightCapNote => {
            "جودات الفيديو تعني «حتى هذا الارتفاع»: إذا لم تتوفر تلك الدقة فسيُستخدم أقرب ارتفاع أقل."
        }
        QualityAudioOnlyNote => "صوت فقط M4A لا يحتاج إلى FFmpeg.",
        QualityFfmpegNote => {
            "تستخدم تنزيلات الفيديو FFmpeg لدمج الفيديو والصوت. صوت فقط (M4A) لا يحتاج إلى FFmpeg."
        }
        QualityMuxingNote => "يوفر هذا الفيديو مساري فيديو وصوت منفصلين يُدمجان باستخدام FFmpeg.",
        PlaylistQualityNote => "تُطبَّق الجودة على كل عنصر سيتم تنزيله. العناصر المتخطّاة لا تُنزَّل.",
        QualityDetailAudio => "صوت فقط، يُحفظ بصيغة M4A. لا حاجة إلى FFmpeg.",
        QualityDetailBest => "أفضل جودة فيديو متاحة",
        QualityUnavailableLive => "لا يمكن تنزيل البث المباشر في هذا الإصدار.",
        QualityUnavailableScheduled => "لا يمكن تنزيل العروض الأولى المجدولة قبل أن تصبح متاحة.",
        QualityUnavailableVideo => "هذا الفيديو غير متاح ولا يمكن تنزيله.",
        QualityUnavailableNoFormats => "لا يحتوي هذا الفيديو على صيغ فيديو قابلة للتنزيل.",
        QualityUnavailableHeightCap => {
            "لا توجد جودة في هذا الفيديو عند حد الارتفاع المحدد أو أقل منه."
        }
        QualityUnavailableAudioOnly => "لا يحتوي هذا الفيديو على مسار صوت فقط M4A.",

        // Playlist page and panel.
        PlaylistPlaceholder => "افتح قائمة تشغيل من يوتيوب لعرض عناصرها هنا.",
        PlaylistLoading => "جارٍ تحميل قائمة التشغيل",
        PlaylistNoPlayableHint => "لا توجد عناصر قابلة للتشغيل يمكن تنزيلها من قائمة التشغيل هذه.",
        PlaylistNoSelectionError => "حدّد عنصرًا متاحًا واحدًا على الأقل لتنزيله.",
        PlaylistNoSelectionHint => {
            "حدّد عنصرًا متاحًا واحدًا على الأقل لتفعيل تنزيل المحدد، أو استخدم تنزيل الكل."
        }
        PlaylistDownloadSelected => "تنزيل المحدد",
        PlaylistDownloadAll => "تنزيل الكل",
        PlaylistSelectionGroupAria => "تحديد قائمة التشغيل",
        PlaylistSelectAll => "تحديد الكل",
        PlaylistSelectAllUnavailable => "تحديد الكل غير متاح: لا توجد عناصر قابلة للتشغيل",
        PlaylistClearAll => "مسح الكل",
        PlaylistClearAllUnavailable => "مسح الكل غير متاح: لا توجد عناصر محددة",
        PlaylistNowPlaying => "قيد التشغيل الآن",
        PlaylistPageTitle => "قائمة تشغيل يوتيوب",
        PlaylistPageDescription => {
            "تصفّح عناصر قائمة التشغيل وحدّد الفيديوهات لتنزيلها وعاين ما سيُنزّل أو يُتخطّى وانتقل إلى أي عنصر متاح. يبدأ أول عنصر متاح تلقائيًا."
        }
        PlaylistEmptySectionAria => "لم يتم تحديد قائمة تشغيل",
        PlaylistEmptyTitle => "افتح قائمة تشغيل من يوتيوب",
        PlaylistEmptyDescription => "الصق رابط قائمة تشغيل في صفحة المشاهدة لعرض عناصرها هنا.",
        PlaylistUnavailableDeleted => "فيديو محذوف",
        PlaylistUnavailablePrivate => "فيديو خاص",
        PlaylistUnavailableMissingId => "معرّف الفيديو مفقود",
        PlaylistUnavailableGeneric => "فيديو غير متاح",

        // Downloads formatting and page.
        DownloadStatusQueued => "في الانتظار",
        DownloadStatusDownloading => "جارٍ التنزيل",
        DownloadStatusCompleted => "مكتمل",
        DownloadStatusFailed => "فشل",
        DownloadStatusPaused => "متوقف مؤقتًا",
        DownloadStatusCanceled => "ملغى",
        DownloadStageMuxing => "دمج",
        DownloadStageProcessing => "معالجة",
        DownloadUntitled => "تنزيل بلا عنوان",
        DownloadNoteQueued => "في الانتظار داخل القائمة.",
        DownloadNotePaused => "متوقف مؤقتًا. استأنف للمتابعة.",
        DownloadNoteCanceled => "تم الإلغاء. أُزيلت الملفات الجزئية.",
        DownloadNoteCompleted => "اكتمل وحُفظ في مكتبتك.",
        DownloadRetryLimitReached => "تم بلوغ حد إعادة المحاولة. ابدأ تنزيلًا جديدًا من صفحة الفيديو.",
        DownloadStatsTransferred => "المنقول",
        DownloadStatsSpeed => "السرعة",
        DownloadStatsEta => "الوقت المتبقي",
        DownloadActionPause => "إيقاف مؤقت",
        DownloadActionResume => "استئناف",
        DownloadActionRetryFailed => "إعادة محاولة الفاشلة",
        DownloadFilterAll => "الكل",
        DownloadFilterActive => "النشطة",
        DownloadFilterCompleted => "المكتملة",
        DownloadFilterFailed => "الفاشلة",
        DownloadsEmptyAllTitle => "لا توجد تنزيلات بعد",
        DownloadsEmptyAllDescription => {
            "ابدأ تنزيلًا من فيديو في صفحة المشاهدة. تظهر هنا المهام النشطة والمكتملة والفاشلة."
        }
        DownloadsEmptyActiveTitle => "لا توجد تنزيلات نشطة",
        DownloadsEmptyActiveDescription => {
            "تظهر هنا المهام التي في الانتظار أو قيد التنزيل أو المتوقفة مؤقتًا."
        }
        DownloadsEmptyCompletedTitle => "لا توجد تنزيلات مكتملة",
        DownloadsEmptyCompletedDescription => "تظهر هنا التنزيلات المكتملة بمجرد انتهاء التنزيل.",
        DownloadsEmptyFailedTitle => "لا توجد تنزيلات فاشلة",
        DownloadsEmptyFailedDescription => "تظهر هنا التنزيلات الفاشلة والملغاة.",
        DownloadsPageTitle => "قائمة التنزيلات",
        DownloadsActionFailed => "فشل إجراء التنزيل",
        DownloadsLoadingAria => "جارٍ تحميل التنزيلات",
        DownloadsEmptySectionAria => "لا توجد تنزيلات",
        DownloadsTabsAria => "عوامل تصفية التنزيلات",
        DownloadsShowAll => "عرض كل التنزيلات",
        CancelDialogTitle => "إلغاء التنزيل؟",
        CancelDialogDescription => {
            "يؤدي هذا إلى إيقاف التنزيل وإزالة ملفاته الجزئية. لا تتأثر الملفات المكتملة."
        }
        CancelDialogKeep => "متابعة التنزيل",
        CancelDialogConfirm => "إلغاء التنزيل",
        GroupCancelDialogTitle => "إلغاء تنزيل قائمة التشغيل؟",
        GroupCancelDialogDescription => {
            "يؤدي هذا إلى إيقاف كل عنصر في الانتظار أو قيد التنزيل أو المتوقف مؤقتًا في قائمة التشغيل هذه وإزالة ملفاته الجزئية. لا تتأثر العناصر المكتملة والفاشلة."
        }
        GroupCancelConfirm => "إلغاء تنزيل قائمة التشغيل",
        GroupPlaylistProgress => "تقدم قائمة التشغيل",
        GroupCountersAria => "عدادات تنزيل قائمة التشغيل",
        GroupCounterRunning => "قيد التشغيل",
        GroupCounterQueued => "في الانتظار",
        GroupCounterPaused => "متوقف مؤقتًا",
        GroupCounterCompleted => "مكتمل",
        GroupCounterFailed => "فشل",
        GroupCounterCanceled => "ملغى",
        GroupCounterSkipped => "متخطّى",
        GroupSummaryLoading => "جارٍ تحميل ملخص قائمة التشغيل...",
        GroupRetrySummary => "إعادة محاولة الملخص",
        GroupRetryLimitNote => {
            "بلغت بعض العناصر الفاشلة حد إعادة المحاولة. ابدأ تنزيلًا جديدًا من صفحة قائمة التشغيل للمحاولة مجددًا."
        }
        GroupEmptyEntries => {
            "لا توجد عناصر فردية لهذه المجموعة. لم تُضف العناصر المتخطّاة إلى قائمة الانتظار."
        }
        GroupEntryProgress => "تقدم العنصر",
        GroupNotePaused => "متوقف مؤقتًا. استأنف من المجموعة أو العنصر.",
        GroupNoteCompleted => "مكتمل.",
        GroupEntryRetryLimit => "تم بلوغ حد إعادة المحاولة لهذا العنصر.",

        // Library.
        LibraryPageTitle => "مكتبتك",
        LibraryPageDescription => {
            "تصفّح التنزيلات المكتملة وشغّلها محليًا وافتح مجلدها أو احذف الملفات المنزّلة بأمان."
        }
        LibraryDeleteModalTitle => "إزالة من المكتبة؟",
        LibraryActionErrorTitle => "فشل إجراء المكتبة",
        LibraryRefreshErrorTitle => "فشل تحديث المكتبة",
        LibraryDismissNoticeAria => "إغلاق الإشعار",
        LibraryLoadingAria => "جارٍ تحميل المكتبة",
        LibraryControlsAria => "بحث المكتبة وعوامل التصفية",
        LibrarySearchFilterAria => "البحث في المكتبة وتصفيتها",
        LibrarySearchLabel => "بحث",
        LibrarySearchPlaceholder => "ابحث بالعنوان أو القناة",
        LibraryClearSearchAria => "مسح البحث",
        LibraryAllPlaylists => "كل قوائم التشغيل",
        LibraryClearFilters => "مسح عوامل التصفية",
        LibraryRefreshAria => "تحديث المكتبة",
        LibraryRefreshLabel => "تحديث",
        LibraryRefreshing => "جارٍ تحديث المكتبة…",
        LibraryLiveUnavailable => {
            "التحديثات المباشرة غير متاحة. استخدم تحديث لتحديث المكتبة بعد اكتمال تنزيل."
        }
        LibraryLocalPlayerAria => "المشغّل المحلي",
        LibraryEmptyTitle => "مكتبتك فارغة",
        LibraryEmptyDescription => {
            "تظهر التنزيلات المكتملة هنا تلقائيًا. ابدأ تنزيلًا من فيديو في صفحة المشاهدة."
        }
        LibraryNoMatchesTitle => "لا توجد عناصر مطابقة",
        LibraryNoMatchesDescription => {
            "لا توجد عناصر في المكتبة تطابق بحثك أو عامل تصفية قائمة التشغيل."
        }
        LibraryItemsAria => "عناصر المكتبة",
        LibrarySizeLabel => "الحجم",
        LibraryDownloadedLabel => "تاريخ التنزيل",
        LibraryMissingNote => {
            "ملف هذا العنصر مفقود على القرص. تشغيل وفتح المجلد معطّلان؛ لا يزال بإمكانك إزالة سجل المكتبة."
        }
        LibraryOpenFolder => "فتح المجلد",
        LibraryPlay => "تشغيل",
        LibraryDelete => "حذف",
        LibraryRemove => "إزالة",
        LibraryStatusAvailable => "متاح",
        LibraryStatusMissing => "مفقود",
        LibraryDeleteMissingTitle => "إزالة العنصر المفقود؟",
        LibraryDeleteTitle => "حذف الملف المنزّل؟",
        LibraryDeleteMissingDescription => {
            "ملف هذا العنصر مفقود بالفعل من القرص. سيؤدي هذا إلى إزالة سجل المكتبة فقط؛ لن يُمس أي شيء آخر على القرص."
        }
        LibraryDeleteDescription => {
            "يؤدي هذا إلى حذف الملف نهائيًا من القرص وإزالته من مكتبتك. لا يمكن التراجع عن هذا الإجراء."
        }
        LibraryDeleteMissingConfirm => "إزالة السجل",
        LibraryDeleteConfirm => "حذف نهائيًا",
        LibraryDeleteTargetLabel => "العنصر",
        LibraryDeleteWorking => "جارٍ التنفيذ…",
        MonthJan => "يناير",
        MonthFeb => "فبراير",
        MonthMar => "مارس",
        MonthApr => "أبريل",
        MonthMay => "مايو",
        MonthJun => "يونيو",
        MonthJul => "يوليو",
        MonthAug => "أغسطس",
        MonthSep => "سبتمبر",
        MonthOct => "أكتوبر",
        MonthNov => "نوفمبر",
        MonthDec => "ديسمبر",

        // Local player (T-504).
        LocalPlayerBack => "العودة إلى المكتبة",
        LocalPlayerEyebrow => "المشغّل المحلي",
        LocalPlayerLoadingItem => "جارٍ تحميل العنصر…",
        LocalPlayerClose => "إغلاق المشغّل",
        LocalPlayerLoadingAria => "جارٍ تحميل المشغّل",
        LocalPlayerLoadingDetails => "جارٍ تحميل تفاصيل العنصر…",
        LocalPlayerMissingFileTitle => "الملف مفقود",
        LocalPlayerMissingFileMessage => {
            "ملف هذا العنصر مفقود على القرص، لذا لا يمكن تشغيله. عُد إلى المكتبة لاختيار عنصر آخر أو إزالة هذا السجل."
        }
        LocalPlayerNotFoundTitle => "العنصر غير موجود",
        LocalPlayerNotFoundMessage => {
            "لم يعد هذا العنصر موجودًا في مكتبتك. عُد إلى المكتبة واختر عنصرًا آخر."
        }
        LocalPlayerInvalidIdTitle => "تعذّر تشغيل هذا العنصر",
        LocalPlayerInvalidIdMessage => {
            "لا يمكن تشغيل عنصر المكتبة هذا لأن معرّفه غير صالح. عُد إلى المكتبة واختر عنصرًا آخر."
        }
        LocalPlayerMediaErrorTitle => "تعذّر تشغيل هذا الملف",
        LocalPlayerMediaErrorMessage => {
            "تعذّر تشغيل الفيديو. قد يكون الملف مفقودًا أو تالفًا أو بصيغة لا يستطيع هذا التطبيق تشغيلها. حاول مرة أخرى أو عُد إلى المكتبة."
        }
        LocalPlayerLibraryErrorTitle => "تعذّر تحميل العنصر",
        LocalPlayerLibraryErrorMessage => {
            "تعذّر تحميل تفاصيل المكتبة لهذا العنصر. حاول مرة أخرى أو عُد إلى المكتبة."
        }
        LocalPlayerMediaErrorInterrupted => "توقف التشغيل قبل أن يُحمَّل الملف.",
        LocalPlayerMediaErrorRead => "تعذّرت قراءة الملف من التخزين المحلي.",
        LocalPlayerMediaErrorDamaged => {
            "الملف تالف أو يستخدم صيغة لا يستطيع هذا التطبيق فكّ ترميزها."
        }
        LocalPlayerMediaErrorUnsupported => "صيغة هذا الملف غير مدعومة في المشغّل المدمج.",
        LocalPlayerMediaErrorGeneric => "تعذّر تشغيل الملف.",
        LocalPlayerItemDetailsAria => "تفاصيل العنصر",
        LocalPlayerLoadingVideo => "جارٍ تحميل الفيديو",
        LocalPlayerLoadingVideoText => "جارٍ تحميل الفيديو…",
        LocalPlayerControlsAria => "عناصر التحكم بالتشغيل",
        LocalPlayerMute => "كتم الصوت",
        LocalPlayerUnmute => "إلغاء كتم الصوت",
        LocalPlayerSeek => "الانتقال",
        LocalPlayerPlaybackTimeAria => "وقت التشغيل",
        LocalPlayerVolume => "مستوى الصوت",
        LocalPlayerFullscreen => "ملء الشاشة",
        LocalPlayerExitFullscreen => "الخروج من ملء الشاشة",
        LocalPlayerPlayRejected => "تعذّر بدء التشغيل. اضغط تشغيل مرة أخرى.",
        LocalPlayerBuffering => "جارٍ التخزين المؤقت…",

        // Settings.
        SettingsErrorConcurrency => "يجب أن يكون التزامن عددًا صحيحًا بين 1 و3.",
        SettingsErrorPathControl => "يجب ألا يحتوي المسار على أحرف تحكم.",
        SettingsErrorPathWhitespace => "يجب ألا يحتوي المسار على مسافات في البداية أو النهاية.",
        SettingsErrorPathAbsolute => "يجب أن يكون المسار مسارًا مطلقًا.",
        SettingsErrorPathRoot => "يجب ألا يكون المسار جذر نظام الملفات.",
        SettingsEngineWarningInvalidCustomPath => {
            "المسار المخصص غير صالح. أدخل مسارًا مطلقًا للملف التنفيذي أو امسحه لاستخدام الاكتشاف عبر PATH."
        }
        SettingsEngineWarningVersionProbeFailed => {
            "تم العثور على المحرك، لكن تعذّر التحقق من إصداره. تأكد من أنه ملف تنفيذي يعمل أو اختر مسارًا آخر."
        }
        SettingsEngineWarningVersionUnrecognized => {
            "تم العثور على المحرك، لكنه لم يُبلغ عن إصدار معروف. تأكد من أنه ملف تنفيذي يعمل أو اختر مسارًا آخر."
        }
        SettingsEngineWarningYtDlpVersionOld => {
            "إصدار yt-dlp هذا قديم. حدّث yt-dlp للحصول على أفضل توافق."
        }
        SettingsEngineWarningUnknown => "أبلغ المحرك عن تحذير. تحقق من المسار المُهيّأ.",
        SettingsEngineSetupGuidance => {
            "لا يثبّت Fetchly المحركات الخارجية ولا يحدّثها ولا يشغّل أوامر إعداد لها. ثبّت yt-dlp وFFmpeg عبر مدير حزم نظامك أو من إصداراتهما الرسمية، ثم اختر مسارات الملفات التنفيذية هنا أو اجعلها متاحة في PATH."
        }
        SettingsEngineStatusSavedPathsNote => {
            "تتحقق حالة المحرك من المسارات المحفوظة. احفظ التغييرات قبل تحديث المحركات بعد تعديل مسار."
        }
        SettingsYtDlpAvailableGuidance => "yt-dlp جاهز لبيانات الفيديو والبحث والتنزيلات.",
        SettingsYtDlpMissingGuidance => {
            "yt-dlp غير مثبّت أو غير مُهيّأ. ثبّت yt-dlp وتأكد من توافره في PATH، أو اختر مسار ملفه التنفيذي أعلاه."
        }
        SettingsYtDlpNotExecutableGuidance => {
            "تعذّر تشغيل مسار yt-dlp. اختر ملفًا تنفيذيًا لـ yt-dlp أو امسح المسار للبحث في PATH."
        }
        SettingsFfmpegAvailableGuidance => "FFmpeg جاهز لدمج الفيديو والصوت في تنزيلات الفيديو.",
        SettingsFfmpegMissingGuidance => {
            "FFmpeg غير مثبّت أو غير مُهيّأ. ثبّته لتنزيلات الفيديو، أو اختر مسار ملفه التنفيذي أعلاه. تنزيلات صوت فقط (M4A) تعمل بدون FFmpeg."
        }
        SettingsFfmpegNotExecutableGuidance => {
            "تعذّر تشغيل مسار FFmpeg. اختر ملفًا تنفيذيًا لـ FFmpeg أو امسح المسار للبحث في PATH."
        }
        SettingsEngineStateAvailable => "متاح",
        SettingsEngineStateMissing => "غير موجود",
        SettingsEngineStateNotExecutable => "غير قابل للتشغيل",
        SettingsDefaultDownloadDirLabel => "الافتراضي (Downloads/Fetchly)",
        SettingsAutoDetectEngineLabel => "اكتشاف تلقائي في PATH",
        SettingsQualityNoteBest => "يختار أفضل جودة متاحة تلقائيًا.",
        SettingsQualityNote1080 => "حتى 1080p؛ يعود إلى أقرب جودة أقل.",
        SettingsQualityNote720 => "حتى 720p؛ يعود إلى أقرب جودة أقل.",
        SettingsQualityNote480 => "حتى 480p؛ يعود إلى أقرب جودة أقل.",
        SettingsQualityNote360 => "حتى 360p؛ يعود إلى أقرب جودة أقل.",
        SettingsQualityNoteAudio => "صوت فقط M4A. لا حاجة إلى FFmpeg.",
        SettingsLoadErrorTitle => "تعذّر تحميل الإعدادات",
        SettingsSaveErrorTitle => "تعذّر حفظ الإعدادات",
        SettingsPickerErrorTitle => "تعذّر فتح المنتقي",
        SettingsEngineStatusErrorTitle => "حالة المحرك غير متاحة",
        SettingsEngineRefreshErrorTitle => "تعذّر تحديث حالة المحرك",
        SettingsSavedNotice => {
            "تم حفظ الإعدادات. تسري التغييرات فورًا؛ ينطبق التزامن على التنزيلات التي تبدأ من الآن فصاعدًا."
        }
        SettingsSavedEngineNotice => {
            "تم حفظ الإعدادات. تُحدَّث حالة المحرك للمسارات المحفوظة؛ ينطبق التزامن على التنزيلات التي تبدأ من الآن فصاعدًا."
        }
        SettingsThemeNoteSystem => "يتبع مظهر نظامك الفاتح أو الداكن.",
        SettingsThemeNoteLight => "استخدم المظهر الفاتح دائمًا.",
        SettingsThemeNoteDark => "استخدم المظهر الداكن دائمًا.",
        SettingsPageDescription => {
            "اضبط تسجيل الدخول إلى حساب YouTube والتنزيلات والمحركات الخارجية واللغة والمظهر. تُطبَّق التغييرات فورًا بعد الحفظ."
        }
        SettingsGeneralTitle => "عام",
        SettingsGeneralDescription => "تُطبَّق اللغة والمظهر فورًا بعد الحفظ دون إعادة تشغيل التطبيق.",
        SettingsAppearanceLanguageLegend => "المظهر واللغة",
        SettingsLanguageLabel => "اللغة",
        SettingsLanguageEnglishNote => "واجهة من اليسار إلى اليمين.",
        SettingsLanguageArabicNote => "واجهة من اليمين إلى اليسار.",
        SettingsLanguageHint => "تُحدَّث لغة الواجهة واتجاه النص فورًا بعد الحفظ.",
        SettingsThemeLabel => "المظهر",
        SettingsThemeHint => "تُطبَّق تغييرات المظهر فورًا بعد الحفظ.",
        SettingsDownloadsSectionDescription => {
            "اختر مكان حفظ الملفات والجودة الافتراضية وعدد التنزيلات المتزامنة والإشعارات."
        }
        SettingsDownloadPreferencesLegend => "تفضيلات التنزيل",
        SettingsDownloadFolderLabel => "مجلد التنزيل",
        SettingsDownloadFolderPlaceholder => "مجلد التنزيلات الافتراضي (Fetchly)",
        SettingsChooseFolder => "اختيار مجلد…",
        SettingsResetDefault => "إعادة إلى الافتراضي",
        SettingsDownloadFolderHint => {
            "اتركه فارغًا لاستخدام مجلد Fetchly الافتراضي في التنزيلات. تغيير مجلد التنزيل لا ينقل الملفات الموجودة؛ تحتفظ المكتبة بمساراتها الحالية."
        }
        SettingsSavedPrefix => "المحفوظ: ",
        SettingsDefaultQualityLabel => "الجودة الافتراضية",
        SettingsDefaultQualityHint => {
            "تُحدَّد مسبقًا في نافذة التنزيل؛ يمكنك تغييرها قبل كل تنزيل. جودات الفيديو تعني حتى الارتفاع المختار. صوت فقط M4A لا يحتاج إلى FFmpeg."
        }
        SettingsConcurrencyLabel => "التنزيلات المتزامنة",
        SettingsConcurrencyHint => {
            "عدد التنزيلات التي يمكن تشغيلها في الوقت نفسه (1–3). يسري على التنزيلات التي تبدأ بعد الحفظ."
        }
        SettingsNotificationsLabel => "إشعارات التنزيل",
        SettingsNotificationsHint => "عرض إشعار سطح مكتب عند اكتمال التنزيل أو فشله.",
        SettingsEnginesTitle => "المحركات",
        SettingsEnginesDescription => {
            "أدوات خارجية تُستخدم للتنزيل: yt-dlp وFFmpeg. المسارات اختيارية؛ اتركها فارغة للاكتشاف عبر PATH."
        }
        SettingsEnginePathsLegend => "مسارات المحركات",
        SettingsYtDlpPathLabel => "مسار ملف yt-dlp التنفيذي (اختياري)",
        SettingsYtDlpPlaceholder => "اكتشاف yt-dlp تلقائيًا في PATH",
        SettingsChooseFile => "اختيار ملف…",
        SettingsClear => "مسح",
        SettingsYtDlpHint => "اتركه فارغًا للبحث في PATH. أدخل مسارًا مطلقًا لملف yt-dlp تنفيذي محدد.",
        SettingsFfmpegPathLabel => "مسار ملف FFmpeg التنفيذي (اختياري)",
        SettingsFfmpegPlaceholder => "اكتشاف FFmpeg تلقائيًا في PATH",
        SettingsFfmpegHint => {
            "اتركه فارغًا للبحث في PATH. FFmpeg مطلوب لتنزيلات الفيديو؛ صوت فقط (M4A) لا يحتاجه."
        }
        SettingsEngineStatusTitle => "حالة المحركات",
        SettingsRefreshEngines => "تحديث المحركات",
        SettingsEngineVersionPrefix => "الإصدار ",
        SettingsRefreshingEngineStatus => "جارٍ تحديث حالة المحركات…",
        SettingsCheckingEngineStatus => "جارٍ التحقق من حالة المحركات",
        SettingsEngineUnavailable => {
            "حالة المحرك غير متاحة الآن. استخدم تحديث المحركات للمحاولة مرة أخرى."
        }
        SettingsUnsavedChanges => "لديك تغييرات غير محفوظة.",
        SettingsDiscardChanges => "تجاهل التغييرات",
        SettingsSaveChanges => "حفظ التغييرات",

        // YouTube account sign-in (T-806).
        SettingsYouTubeAccountTitle => "حساب YouTube",
        SettingsYouTubeAccountDescription => {
            "تسجيل دخول رسمي اختياري عبر Google/YouTube لمشاهدة المحتوى الخاص أو غير المدرج المصرّح لك بالوصول إليه وتنزيله."
        }
        SettingsYouTubeAccountConnected => "متصل",
        SettingsYouTubeAccountDisconnected => "غير متصل",
        SettingsYouTubeAccountLoading => "جارٍ التحقق من حساب YouTube...",
        SettingsYouTubeAccountConnectedNote => {
            "يمكنك مشاهدة المحتوى الخاص المشارَك مع هذا الحساب وتنزيله باستخدام المشغّل العادي ومسار التنزيل."
        }
        SettingsYouTubeAccountDisconnectedNote => {
            "سجّل الدخول بحساب Google/YouTube الخاص بك لمشاهدة المحتوى الخاص الذي تملكه أو تمت دعوتك لمشاهدته وتنزيله. لا يرى Fetchly كلمة مرورك أبدًا ولا يستورد كوكيز المتصفحات الخارجية."
        }
        SettingsYouTubeAccountSignIn => "تسجيل الدخول عبر YouTube",
        SettingsYouTubeAccountDisconnect => "فصل الحساب",
        SettingsYouTubeAccountOpened => "أكمل تسجيل الدخول في نافذة YouTube ثم عُد إلى Fetchly.",
        SettingsYouTubeAccountNotCompleted => "لم يكتمل تسجيل الدخول. يمكنك المحاولة مرة أخرى.",
        SettingsYouTubeAccountConnectedNotice => {
            "تم ربط حساب YouTube. يمكن مشاهدة المحتوى الخاص المصرّح به وتنزيله مثل المحتوى العام."
        }
        SettingsYouTubeAccountDisconnectedNotice => {
            "تم فصل حساب YouTube ومسح بيانات التصفح المحلية."
        }
        SettingsYouTubeAccountActionErrorTitle => "فشل إجراء حساب YouTube",
        SettingsYouTubeAccountPrivacyNote => {
            "تبقى بيانات الجلسة في تخزين WebView المحلي للتطبيق بأذونات مقيّدة. تعرض بطاقة الحساب اسم العرض الذي يعيده YouTube للحساب المسجّل؛ ولا يُخزَّن محليًا في SQLite سوى هذا الاسم وحالة الاتصال ووقت الاتصال. للتنزيلات المصرّح بها، يمرّر Fetchly جلسة YouTube الخاصة بهذا التطبيق فقط إلى عملية yt-dlp المحلية عبر ملف كوكيز خاص مؤقت يُحذف بعد كل مهمة؛ ولا يستورد كوكيز المتصفحات الخارجية ولا يخزّن أو يسجّل عناوين البريد الإلكتروني أو الكوكيز أو الرموز ولا يرسلها إلى أي مكان آخر."
        }
        WatchPrivateSignInHint => {
            "يبدو أن هذا الفيديو خاص. إذا كان حسابك يملكه أو تمت دعوتك لمشاهدته، فسجّل الدخول عبر YouTube لمشاهدته أو تنزيله."
        }
        WatchPrivateAccessNote => {
            "يمكن مشاهدة المحتوى الخاص والمصادَق عليه وتنزيله عندما يكون حساب YouTube المسجّل مصرّحًا له بالوصول إليه."
        }
        WatchPrivateSignInAction => "تسجيل الدخول لمشاهدة الفيديو الخاص أو تنزيله",
        WatchPrivateSignInConnected => {
            "تم ربط حساب YouTube. إذا لم يعمل الفيديو بعد، فافتحه على YouTube. يمكن مشاهدة المحتوى الخاص المصرّح به وتنزيله مثل المحتوى العام."
        }
        WatchPrivateSignInPending => "أكمل تسجيل الدخول في نافذة YouTube ثم عُد إلى Fetchly.",
        WatchPrivateAccountErrorTitle => "فشل تسجيل الدخول عبر YouTube",

        // YouTube player.
        PlayerStateUnstarted => "لم يبدأ",
        PlayerStateEnded => "انتهى",
        PlayerStatePlaying => "قيد التشغيل",
        PlayerStatePaused => "متوقف مؤقتًا",
        PlayerStateBuffering => "جارٍ التخزين المؤقت",
        PlayerStateVideoCued => "الفيديو جاهز",
        PlayerStateUnknown => "غير معروف",
        PlayerConnectionIdle => "خامل",
        PlayerConnectionLoadingEmbed => "جارٍ تحميل التضمين",
        PlayerConnectionListening => "جارٍ الاتصال",
        PlayerConnectionConnected => "متصل",
        PlayerConnectionTimedOut => "لم يستجب المشغّل",
        PlayerErrorInvalidVideoIdTitle => "هذا ليس معرّف فيديو يوتيوب صالحًا.",
        PlayerErrorInvalidVideoIdGuidance => {
            "استخدم معرّف فيديو يوتيوب من 11 حرفًا (أحرف وأرقام و- أو _)."
        }
        PlayerErrorInvalidRequestTitle => "رفض يوتيوب طلب المشغّل باعتباره غير صالح.",
        PlayerErrorInvalidRequestGuidance => "أعد تحميل المشغّل أو جرّب فيديو عامًا آخر.",
        PlayerErrorHtml5PlayerTitle => {
            "تعذّر على مشغّل HTML5 من يوتيوب تشغيل هذا الفيديو في عرض الويب الخاص بالتطبيق."
        }
        PlayerErrorHtml5PlayerGuidance => {
            "أعد تحميل المشغّل أو تحقق من دعم الوسائط في عرض الويب أو جرّب فيديو آخر."
        }
        PlayerErrorVideoNotFoundTitle => "هذا الفيديو غير متاح لأنه أُزيل أو أصبح خاصًا أو حُذف.",
        PlayerErrorVideoNotFoundGuidance => "جرّب فيديو عامًا آخر.",
        PlayerErrorEmbeddingDisabledTitle => {
            "لا يمكن تشغيل هذا الفيديو في مشغّل مضمّن لأن المالك عطّل التضمين أو لأن الفيديو غير متاح."
        }
        PlayerErrorEmbeddingDisabledGuidance => {
            "لا يتجاوز Fetchly قيود التضمين أبدًا. افتح الفيديو على YouTube بدلًا من ذلك."
        }
        PlayerErrorOriginConfigurationTitle => {
            "رفض يوتيوب التضمين لأن أصل التطبيق ليس أصل ويب HTTP(S) مقبولًا (الخطأ 153)."
        }
        PlayerErrorOriginConfigurationGuidance => {
            "يعمل التشغيل في التطوير (http://localhost:1420). تحتاج حزم لينكس إلى استراتيجية أصل الاسترجاع المحلي؛ لا تُحاول أي تجاوز للأصل."
        }
        PlayerErrorConnectionTimeoutTitle => "لم يستجب مشغّل يوتيوب.",
        PlayerErrorConnectionTimeoutGuidance => {
            "تحقق من اتصالك بالإنترنت ثم أعد تحميل المشغّل أو جرّب فيديو آخر."
        }
        PlayerErrorBridgeUnavailableTitle => "تعذّر بدء مشغّل يوتيوب في عرض الويب هذا.",
        PlayerErrorBridgeUnavailableGuidance => "أعد تحميل الصفحة أو أعد تشغيل Fetchly.",
        PlayerErrorUnknownTitle => "أبلغ يوتيوب عن خطأ مشغّل غير معروف.",
        PlayerErrorUnknownGuidance => "أعد تحميل المشغّل أو جرّب فيديو عامًا آخر.",
        PlayerSectionAria => "مشغّل يوتيوب",
        PlayerControlsAria => "عناصر التحكم بالتشغيل",
        PlayerVolumeLevelAria => "مستوى الصوت",

        // Single-video download dialog.
        DownloadDialogTitle => "تنزيل الفيديو",
        DownloadDialogDescription => "اختر الجودة وراجع الوجهة قبل بدء التنزيل.",
        ExistingFilesNote => {
            "لا تُستبدل الملفات الموجودة أبدًا. إذا كان هناك ملف بهذا الاسم بالفعل، يضيف Fetchly رقمًا مثل (2)."
        }
        ExistingDownloadsLookupErrorNote => {
            "تعذّر التحقق من التنزيلات الموجودة. لا يزال بإمكانك بدء تنزيل؛ يتحقق Fetchly من التكرارات قبل البدء."
        }
        SettingsFallbackNote => {
            "تعذّر تحميل الإعدادات المحفوظة، لذا تُستخدم الخيارات الافتراضية لهذا التنزيل."
        }
        DownloadStartedTitle => "بدأ التنزيل",
        QualityHeading => "الجودة",
        DownloadDialogNotReady => "معلومات الفيديو ليست جاهزة بعد.",
        DownloadDialogVideoEyebrow => "فيديو",
        DownloadDialogDestinationHeading => "الوجهة",
        DownloadDialogFolderLabel => "المجلد",
        DownloadDialogFileNameLabel => "اسم الملف",
        DownloadDialogUnavailable => "غير متاح",
        DownloadDialogCheckingExisting => "جارٍ التحقق من التنزيلات الموجودة...",
        DownloadDialogBlockedNote => "بدء تنزيل آخر غير متاح حتى تنتهي هذه المهمة أو تفشل أو تُلغى.",
        DuplicateActiveRunning => "هذا الفيديو قيد التنزيل بالفعل. لن يبدأ Fetchly نسخة ثانية.",
        DuplicateActiveQueued => {
            "هذا الفيديو في قائمة انتظار التنزيل بالفعل. لن يبدأ Fetchly نسخة ثانية."
        }
        DuplicateActivePaused => {
            "لهذا الفيديو تنزيل متوقف مؤقتًا. استأنفه أو ألغِه في التنزيلات قبل بدء آخر."
        }
        DuplicateActiveGeneric => "لهذا الفيديو تنزيل نشط بالفعل. لن يبدأ Fetchly نسخة ثانية.",
        DuplicateCompleted => {
            "هذا الفيديو موجود بالفعل في تنزيلاتك. يُمنع بدء تنزيله مجددًا إذا كان الملف الموجود ما زال هناك."
        }
        DownloadStartQueuedMessage => {
            "التنزيل في الانتظار. أُضيف هذا الفيديو إلى قائمة انتظار التنزيلات."
        }
        DownloadStartRunningMessage => "بدأ التنزيل. تابع تقدمه في التنزيلات.",
        DownloadStartCompletedMessage => "اكتمل التنزيل.",
        DownloadStartPausedMessage => "أُضيف التنزيل ومتوقف مؤقتًا. استأنفه في التنزيلات.",
        DownloadStartFailedMessage => "أُضيف التنزيل لكنه فشل. راجع التنزيلات للتفاصيل.",
        DownloadStartCanceledMessage => "أُضيف التنزيل وتم إلغاؤه.",

        // Playlist start dialog.
        PlaylistStartDialogTitle => "تنزيل قائمة التشغيل",
        PlaylistStartDialogDescription => "اختر الجودة وراجع ما سيتم تنزيله قبل البدء.",
        PlaylistPreviewLoading => "جارٍ التحقق مما سيتم تنزيله...",
        PlaylistAllSkippedNote => "لن يُنزَّل شيء: سيتم تخطّي كل عنصر محدد.",
        PlaylistStartedTitle => "بدأ تنزيل قائمة التشغيل",
        SkipUnavailable => "غير متاح",
        SkipLiveStream => "بث مباشر",
        SkipMissingVideoId => "معرّف الفيديو مفقود",
        SkipDuplicateInPlaylist => "مكرر في قائمة التشغيل",
        SkipAlreadyInLibrary => "موجود في المكتبة",
        SkipActiveDownload => "قيد التنزيل بالفعل",
        SkipCompletedDownload => "تم تنزيله بالفعل",
        SkipUnavailableDeleted => "فيديو محذوف في قائمة التشغيل.",
        SkipUnavailablePrivate => "فيديو خاص في قائمة التشغيل.",
        SkipUnavailableMissingId => "العنصر ليس له معرّف فيديو.",
        SkipUnavailableGeneric => "فيديو غير متاح في قائمة التشغيل.",
        SkipNoValidVideoId => "العنصر ليس له معرّف فيديو صالح.",
        SkipDuplicateGeneric => "مكرر لعنصر سابق.",
        SkipAlreadySavedLibrary => "محفوظ بالفعل في مكتبتك.",
        SkipActiveDownloadDetail => "له تنزيل نشط بالفعل.",
        SkipCompletedDetail => "تم تنزيله وحفظه بالفعل.",
        PlaylistScopeAll => "كل العناصر في قائمة التشغيل هذه",
        PlaylistDialogNotReady => "معلومات قائمة التشغيل ليست جاهزة بعد.",
        PlaylistPreviewHeading => "معاينة التنزيل",
        PlaylistPreviewRetry => "إعادة محاولة المعاينة",
        PlaylistPreviewFolderFallback => "مجلد قائمة التشغيل",
        PlaylistPreviewWillDownload => "سيتم تنزيله",
        PlaylistPreviewWillSkip => "سيتم تخطّيه",
        PlaylistPreviewSelected => "المحدد",
        PlaylistPreviewSkippedReasons => "أسباب التخطي",
        PlaylistPreviewSkippedEntries => "العناصر المتخطّاة",
        PlaylistPreviewPlaylistFolder => "مجلد قائمة التشغيل",

        // Download notifications (T-604).
        NotificationRegionAria => "إشعارات التنزيل",
        NotificationStartedTitle => "بدأ التنزيل",
        NotificationCompletedTitle => "اكتمل التنزيل",
        NotificationFailedTitle => "فشل التنزيل",
        NotificationPlaylistStartedTitle => "بدأ تنزيل قائمة التشغيل",
        NotificationPlaylistCompletedTitle => "اكتمل تنزيل قائمة التشغيل",
        NotificationPlaylistPartialTitle => "انتهى تنزيل قائمة التشغيل مع مشكلات",
        NotificationPlaylistFailedTitle => "فشل تنزيل قائمة التشغيل",
        NotificationOpenLibrary => "فتح المكتبة",
        NotificationSystemDownloadCompletedTitle => "اكتمل التنزيل",
        NotificationSystemDownloadFailedTitle => "فشل التنزيل",
        NotificationSystemPlaylistCompletedTitle => "اكتملت قائمة التشغيل",
        NotificationSystemPlaylistPartialTitle => "انتهت قائمة التشغيل مع مشكلات",
        NotificationSystemPlaylistFailedTitle => "فشلت قائمة التشغيل",

        // About & diagnostics (T-605).
        AboutAppSectionTitle => "التطبيق",
        AboutAppDescription => {
            "مشغّل ومحمّل يوتيوب خفيف يعمل محليًا أولًا. يُستخدم المشغّل الرسمي المضمّن للتشغيل وأدوات yt-dlp وFFmpeg الخارجية للتنزيل، دون حسابات أو قياس استخدام."
        }
        AboutAppVersionLabel => "الإصدار",
        AboutAppIdentifierLabel => "معرّف التطبيق",
        AboutLicenseLabel => "الترخيص",
        AboutLicenseValue => "رخصة MIT",
        AboutEnginesSectionTitle => "محركات التنزيل",
        AboutEnginesSectionDescription => {
            "أدوات خارجية يُعثر عليها من الإعدادات أو PATH. لا يضمّن Fetchly هذه الأدوات ولا يثبّتها تلقائيًا."
        }
        AboutSystemSectionTitle => "النظام",
        AboutSystemOsLabel => "نظام التشغيل",
        AboutSystemOsVersionLabel => "إصدار نظام التشغيل",
        AboutSystemArchitectureLabel => "المعمارية",
        AboutSystemWebViewLabel => "محرّك WebView",
        AboutSystemUnknown => "غير مُبلَغ",
        AboutDiagnosticsSectionTitle => "التشخيصات",
        AboutDiagnosticsSectionDescription => {
            "انسخ تقريرًا آمنًا للخصوصية لأغراض استكشاف الأخطاء. يحتوي فقط على تفاصيل التطبيق والمحركات ونظام التشغيل وWebView — بلا مسارات أو أسماء مستخدمين أو عناوين أو عمليات بحث أو ملفات تعريف ارتباط أو رموز أو محتويات سجلات."
        }
        AboutDiagnosticsLoading => "جارٍ تحميل التشخيصات...",
        AboutDiagnosticsLoadErrorTitle => "تعذّر تحميل التشخيصات",
        AboutCopyDiagnostics => "نسخ التشخيصات",
        AboutDiagnosticsCopied => "تم نسخ التشخيصات إلى الحافظة.",
        AboutDiagnosticsCopyFailed => "تعذّر النسخ تلقائيًا. حدّد نص التقرير أدناه وانسخه يدويًا.",
        AboutOpenLogsFolder => "فتح مجلد السجلات",
        AboutLogsFolderOpened => "تم فتح مجلد السجلات.",
        AboutLogsFolderFailedTitle => "تعذّر فتح مجلد السجلات",
        AboutDiagnosticsReportLabel => "تقرير التشخيصات",
        AboutDiagnosticsReportHint => "نص عادي منقّح؛ قابل للتحديد للنسخ اليدوي.",
        AboutDiagnosticsPrivacyNote => {
            "لا يُرفع أي شيء أو يُرسل تلقائيًا. تبقى التشخيصات على هذا الجهاز ما لم تنسخها وتشاركها بنفسك."
        }
        AboutShortcutsSectionTitle => "اختصارات لوحة المفاتيح",
        AboutShortcutsSectionDescription => {
            "اختصارات المشغّل في صفحتي المشاهدة والمكتبة. تُتجاهل الاختصارات أثناء الكتابة في حقل أو عند الضغط على Ctrl أو Alt أو Meta."
        }
        AboutShortcutScopeLabel => "ينطبق على",
        AboutShortcutScopeWatch => "مشغّل المشاهدة",
        AboutShortcutScopeLibrary => "مشغّل المكتبة",
        AboutShortcutScopeBoth => "المشاهدة والمكتبة",
        AboutShortcutKeySpace => "مسافة",
        AboutShortcutKeyArrowLeft => "السهم الأيسر",
        AboutShortcutKeyArrowRight => "السهم الأيمن",
        AboutShortcutKeyM => "حرف M",
        AboutShortcutPlayPauseTitle => "تشغيل / إيقاف مؤقت",
        AboutShortcutPlayPauseDescription => {
            "تبديل التشغيل والإيقاف المؤقت عندما يكون المشغّل جاهزًا."
        }
        AboutShortcutSeekBackTitle => "الرجوع 5 ثوانٍ",
        AboutShortcutSeekBackDescription => "تحريك مؤشر التشغيل للخلف 5 ثوانٍ.",
        AboutShortcutSeekForwardTitle => "التقدّم 5 ثوانٍ",
        AboutShortcutSeekForwardDescription => "تحريك مؤشر التشغيل للأمام 5 ثوانٍ.",
        AboutShortcutMuteTitle => "كتم / إلغاء الكتم",
        AboutShortcutMuteDescription => "تبديل كتم الصوت.",
        AboutDocsSectionTitle => "المستندات",
        AboutDocsSectionDescription => {
            "تُفتح المستندات المحلية في العارض الافتراضي. لا يُجلب أي شيء من الإنترنت، وتُتخطّى المستندات غير المتاحة بأمان."
        }
        AboutDocUserGuide => "دليل المستخدم",
        AboutDocUserGuideDescription => "البحث والتشغيل والتنزيلات والمكتبة والإعدادات.",
        AboutDocUsagePolicy => "سياسة الاستخدام",
        AboutDocUsagePolicyDescription => "محتوى عام ومصرّح به؛ بلا تجاوز لـ DRM أو ضوابط الوصول.",
        AboutDocThirdPartyLicenses => "تراخيص الأطراف الثالثة",
        AboutDocThirdPartyLicensesDescription => "المكتبات المضمّنة وملاحظات المحركات الخارجية.",
        AboutDocEngineSetup => "إعداد المحركات",
        AboutDocEngineSetupDescription => "تثبيت yt-dlp وFFmpeg وضبطهما.",
        AboutDocKeyboardShortcuts => "اختصارات لوحة المفاتيح",
        AboutDocKeyboardShortcutsDescription => "مرجع اختصارات المشغّل.",
        AboutDocOpening => "جارٍ الفتح...",
        AboutDocOpened => "تم الفتح في العارض الافتراضي.",
        AboutDocUnavailable => "هذه المستند غير متاح في هذا الإصدار بعد.",
        AboutDocOpenFailedTitle => "تعذّر فتح المستند",

        // About updates (T-801).
        AboutUpdateSectionTitle => "التحديثات",
        AboutUpdateSectionDescription => {
            "تحقّق من GitHub Releases لمعرفة ما إذا كان هناك إصدار أحدث من Fetchly. لا يتم تنزيل التحديثات أو تثبيتها أبدًا دون موافقتك."
        }
        AboutUpdatePrivacyNote => {
            "تتصل عمليات فحص التحديثات بـ GitHub Releases عبر HTTPS فقط. لا يرسل Fetchly أي بيانات قياس عن بُعد أو بيانات شخصية."
        }
        AboutUpdateCurrentVersionLabel => "الإصدار الحالي",
        AboutUpdateAvailableVersionLabel => "الإصدار المتاح",
        AboutUpdateInstalledVersionLabel => "الإصدار المثبّت",
        AboutUpdatePublishedLabel => "تاريخ النشر",
        AboutUpdateCheckButton => "التحقق من وجود تحديثات",
        AboutUpdateChecking => "جارٍ التحقق من وجود تحديثات...",
        AboutUpdateIdle => "لم يتم التحقق بعد.",
        AboutUpdateUpToDate => "لديك أحدث إصدار.",
        AboutUpdateAvailableTitle => "يتوفر إصدار جديد.",
        AboutUpdateReleaseNotesLabel => "ملاحظات الإصدار",
        AboutUpdateNoNotes => "لم يتم تقديم ملاحظات إصدار لهذا التحديث.",
        AboutUpdateDownloadInstall => "تنزيل التحديث وتثبيته",
        AboutUpdateInstalling => "جارٍ تنزيل التحديث وتثبيته...",
        AboutUpdateInstalledTitle => "تم تثبيت التحديث",
        AboutUpdateInstalledNote => "أعد تشغيل Fetchly لإكمال التحديث إلى الإصدار الجديد.",
        AboutUpdateDialogTitle => "تثبيت التحديث؟",
        AboutUpdateDialogDescription => {
            "راجع ملاحظات الإصدار أدناه. يقوم Fetchly بتنزيل الحزمة الموقّعة والتحقق منها وتثبيتها فقط بعد تأكيدك."
        }
        AboutUpdateDialogConfirm => "تثبيت التحديث",
        AboutUpdateErrorCheckTitle => "تعذّر التحقق من وجود تحديثات",
        AboutUpdateErrorNetworkCheck => {
            "تعذّر الوصول إلى GitHub Releases للتحقق من التحديثات. تحقق من اتصالك بالإنترنت وحاول مرة أخرى."
        }
        AboutUpdateErrorCheckGeneric => "تعذّر على Fetchly التحقق من التحديثات. حاول مرة أخرى لاحقًا.",
        AboutUpdateErrorInstallTitle => "تعذّر تثبيت التحديث",
        AboutUpdateErrorNetworkInstall => {
            "انقطع تنزيل التحديث. تحقق من اتصالك بالإنترنت وحاول مرة أخرى."
        }
        AboutUpdateErrorChanged => {
            "تغيّر التحديث المتاح قبل التثبيت. تحقق من التحديثات ووافق على الإصدار الجديد."
        }
        AboutUpdateErrorInstallGeneric => {
            "تعذّر التحقق من التحديث أو تثبيته. لم يطبّق Fetchly التحديث؛ حاول مرة أخرى لاحقًا."
        }
    }
}

pub(super) fn close_named(title: &str) -> String {
    format!("إغلاق {title}")
}

pub(super) fn about_content_aria(title: &str) -> String {
    format!("محتوى {title}")
}

pub(super) fn about_page_placeholder(title: &str) -> String {
    format!("عنصر نائب لصفحة {title}")
}

pub(super) fn watch_named(title: &str) -> String {
    format!("مشاهدة {title}")
}

pub(super) fn searching_for(query: &str) -> String {
    format!("جارٍ البحث في يوتيوب عن «{query}»...")
}

pub(super) fn no_results_for(query: &str) -> String {
    format!("لم تطابق أي فيديوهات يوتيوب «{query}». جرّب كلمات مفتاحية مختلفة.")
}

pub(super) fn results_heading(query: &str, count: usize) -> String {
    if count == 1 {
        format!("نتيجة واحدة لـ «{query}»")
    } else {
        format!("{count} نتائج لـ «{query}»")
    }
}

pub(super) fn watch_thumbnail_alt(title: &str) -> String {
    format!("صورة مصغرة لـ {title}")
}

pub(super) fn download_unavailable_aria(reason: &str) -> String {
    format!("التنزيل غير متاح: {reason}")
}

pub(super) fn playlist_count(total: u32) -> String {
    if total == 1 {
        "عنصر واحد".to_string()
    } else {
        format!("{total} عنصرًا")
    }
}

pub(super) fn truncation_notice(returned: usize, total: u32) -> String {
    format!("يتم عرض أول {returned} من {total} عنصرًا.")
}

pub(super) fn playlist_selection_summary(selected: usize, playable: usize) -> String {
    format!("تم تحديد {selected} من {playable} عناصر متاحة")
}

pub(super) fn playlist_entries_aria(title: &str) -> String {
    format!("العناصر في {title}")
}

pub(super) fn playlist_select_entry_aria(index: u32, title: &str) -> String {
    format!("تحديد العنصر {index}: {title}")
}

pub(super) fn playlist_play_entry_aria(index: u32, title: &str) -> String {
    format!("تشغيل العنصر {index}: {title}")
}

pub(super) fn playlist_entry_aria(index: u32) -> String {
    format!("العنصر {index}")
}

pub(super) fn download_selected_unavailable_aria(reason: &str) -> String {
    format!("تنزيل المحدد غير متاح: {reason}")
}

pub(super) fn download_all_unavailable_aria(reason: &str) -> String {
    format!("تنزيل الكل غير متاح: {reason}")
}

pub(super) fn quality_detail_fallback(cap: u16, effective: u16) -> String {
    format!("حتى {cap}p - هذا الفيديو يوفر حتى {effective}p")
}

pub(super) fn quality_detail_offered(cap: u16, effective: u16) -> String {
    format!("حتى {cap}p - {effective}p متاح")
}

pub(super) fn quality_detail_cap(cap: u16) -> String {
    format!("حتى {cap}p")
}

pub(super) fn quality_detail_best_height(effective: u16) -> String {
    format!("أفضل ارتفاع متاح: {effective}p")
}

pub(super) fn quality_detail_ffmpeg_suffix(base: &str) -> String {
    format!("{base} - يتطلب FFmpeg")
}

pub(super) fn retries_count(count: u32) -> String {
    format!("مرات إعادة المحاولة: {count}")
}

pub(super) fn transferred_of(amount: &str) -> String {
    format!("من {amount}")
}

pub(super) fn group_total_skipped(total: u32, skipped: u32) -> String {
    format!("{total} الإجمالي · {skipped} متخطّى")
}

pub(super) fn group_summary_error(title: &str, action: &str) -> String {
    format!("{title} {action} يتم عرض التقدم من العناصر المحمّلة.")
}

pub(super) fn download_actions_aria(title: &str) -> String {
    format!("إجراءات {title}")
}

pub(super) fn group_actions_aria(title: &str) -> String {
    format!("إجراءات قائمة التشغيل لـ {title}")
}

pub(super) fn cancel_named(title: &str) -> String {
    format!("إلغاء «{title}»؟")
}

pub(super) fn group_cancel_scope(active: u32) -> String {
    let noun = if active == 1 {
        "عنصر نشط"
    } else {
        "عناصر نشطة"
    };
    format!(
        "سيؤدي هذا إلى إلغاء {active} {noun} في قائمة التشغيل هذه. تبقى العناصر المكتملة والفاشلة كما هي."
    )
}

pub(super) fn toggle_entries_label(expanded: bool, total: usize) -> String {
    let noun = if total == 1 { "عنصر" } else { "عناصر" };
    if expanded {
        format!("إخفاء العناصر ({total} {noun})")
    } else {
        format!("إظهار العناصر ({total} {noun})")
    }
}

pub(super) fn show_more_label(remaining: usize) -> String {
    format!("عرض المزيد (متبقي {remaining})")
}

pub(super) fn download_status_line(status: &str) -> String {
    format!("الحالة: {status}")
}

pub(super) fn library_count_label(total: usize, visible: usize, filtered: bool) -> String {
    if filtered {
        let noun = if total == 1 { "عنصر" } else { "عناصر" };
        format!("عرض {visible} من {total} {noun}")
    } else if total == 1 {
        "عنصر واحد".to_string()
    } else {
        format!("{total} عنصرًا")
    }
}

pub(super) fn playlist_badge(id: &str, index: Option<u32>) -> String {
    match index {
        Some(index) => format!("قائمة التشغيل {id} · #{index}"),
        None => format!("قائمة التشغيل {id}"),
    }
}

pub(super) fn playlist_index_badge(index: u32) -> String {
    format!("#{index}")
}

pub(super) fn play_aria(title: &str, missing: bool) -> String {
    if missing {
        format!("تشغيل {title} (الملف مفقود)")
    } else {
        format!("تشغيل {title}")
    }
}

pub(super) fn open_folder_aria(title: &str, missing: bool) -> String {
    if missing {
        format!("فتح مجلد {title} (الملف مفقود)")
    } else {
        format!("فتح مجلد {title}")
    }
}

pub(super) fn delete_aria(title: &str, missing: bool) -> String {
    if missing {
        format!("إزالة {title} من المكتبة")
    } else {
        format!("حذف {title}")
    }
}

pub(super) fn opened_folder_notice(title: Option<&str>) -> String {
    match title {
        Some(title) => format!("تم فتح المجلد لـ «{title}»."),
        None => "تم فتح المجلد.".to_string(),
    }
}

pub(super) fn opened_player_notice(title: Option<&str>) -> String {
    match title {
        Some(title) => format!("تم فتح «{title}» في مشغّل الفيديو الخاص بالنظام."),
        None => "تم الفتح في مشغّل الفيديو الخاص بالنظام.".to_string(),
    }
}

pub(super) fn removed_notice(title: &str) -> String {
    format!("تمت إزالة «{title}» من مكتبتك.")
}

pub(super) fn deleted_notice(title: &str) -> String {
    format!("تم حذف «{title}» من مكتبتك.")
}

pub(super) fn local_player_video_aria(title: &str) -> String {
    format!("مشغّل الفيديو لـ {title}")
}

pub(super) fn time_of(current: &str, total: &str) -> String {
    format!("{current} من {total}")
}

pub(super) fn player_error_code(code: i64) -> String {
    format!("خطأ يوتيوب {code}")
}

pub(super) fn playlist_scope_selected(count: usize) -> String {
    if count == 1 {
        "عنصر محدد واحد (مع الاحتفاظ بالترقيم الأصلي)".to_string()
    } else {
        format!("{count} عناصر محددة (مع الاحتفاظ بالترقيم الأصلي)")
    }
}

pub(super) fn skip_duplicate_of_index(index: u32) -> String {
    format!("مكرر للعنصر {index} في هذا التحديد.")
}

pub(super) fn playlist_preview_more_skipped(remaining: usize) -> String {
    format!("و{remaining} عناصر أخرى متخطّاة.")
}

pub(super) fn playlist_preview_quality_line(preset_label: &str) -> String {
    format!("الجودة: {preset_label}. يحدد المحرك العنوان النهائي والامتداد لكل عنصر عند التنزيل.")
}

pub(super) fn playlist_started_status(queued: u32, running: u32, skipped: u32) -> String {
    format!("في الانتظار: {queued} · قيد التشغيل: {running} · متخطّى: {skipped}")
}

pub(super) fn playlist_started_message(jobs: u32, skipped: u32) -> String {
    if skipped > 0 {
        format!("تمت إضافة {jobs} عنصرًا إلى التنزيلات؛ تم تخطّي {skipped} أثناء التخطيط.")
    } else {
        format!("تمت إضافة {jobs} عنصرًا إلى التنزيلات.")
    }
}

pub(super) fn library_date(year: u32, month: u32, day: u32, time: Option<&str>) -> String {
    let month_name = match month {
        1 => text(MessageKey::MonthJan),
        2 => text(MessageKey::MonthFeb),
        3 => text(MessageKey::MonthMar),
        4 => text(MessageKey::MonthApr),
        5 => text(MessageKey::MonthMay),
        6 => text(MessageKey::MonthJun),
        7 => text(MessageKey::MonthJul),
        8 => text(MessageKey::MonthAug),
        9 => text(MessageKey::MonthSep),
        10 => text(MessageKey::MonthOct),
        11 => text(MessageKey::MonthNov),
        12 => text(MessageKey::MonthDec),
        _ => text(MessageKey::MonthJan),
    };
    let date = format!("{day} {month_name} {year}");
    match time {
        Some(time) => format!("{date} · {time} UTC"),
        None => date,
    }
}

pub(super) fn sidebar_account_connected_since(date: &str) -> String {
    format!("مسجّل الدخول منذ {date}")
}

pub(super) fn notification_download_started_body(title: &str) -> String {
    format!("جارٍ تنزيل «{title}».")
}

pub(super) fn notification_download_completed_body(title: &str) -> String {
    format!("«{title}» جاهز في مكتبتك.")
}

pub(super) fn notification_download_failed_body(title: &str, reason: &str) -> String {
    format!("فشل «{title}»: {reason}")
}

pub(super) fn notification_playlist_started_body(title: &str) -> String {
    format!("جارٍ تنزيل قائمة التشغيل «{title}».")
}

pub(super) fn notification_playlist_completed_body(
    title: &str,
    completed: u32,
    skipped: u32,
) -> String {
    if skipped > 0 {
        format!("اكتملت «{title}»: {completed} مكتمل، {skipped} متخطّى.")
    } else {
        format!("اكتملت «{title}»: {completed} مكتمل.")
    }
}

pub(super) fn notification_playlist_partial_body(
    title: &str,
    completed: u32,
    failed: u32,
    canceled: u32,
    skipped: u32,
) -> String {
    let mut parts = vec![format!("{completed} مكتمل")];
    if failed > 0 {
        parts.push(format!("{failed} فشل"));
    }
    if canceled > 0 {
        parts.push(format!("{canceled} ملغى"));
    }
    if skipped > 0 {
        parts.push(format!("{skipped} متخطّى"));
    }
    format!("انتهت «{title}»: {}.", parts.join("، "))
}

pub(super) fn notification_playlist_failed_body(
    title: &str,
    failed: u32,
    canceled: u32,
    skipped: u32,
) -> String {
    let mut parts = vec![format!("{failed} فشل")];
    if canceled > 0 {
        parts.push(format!("{canceled} ملغى"));
    }
    if skipped > 0 {
        parts.push(format!("{skipped} متخطّى"));
    }
    format!("انتهت «{title}» مع مشكلات: {}.", parts.join("، "))
}
