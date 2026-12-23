// UI strings in English and Arabic, side by side so neither can be forgotten.
// Arabic is written, not translated word for word (DESIGN-GUIDE §8). Commands and paths stay in Latin.

import 'package:flutter/widgets.dart';

/// The strings for one language.
class S {
  const S(this.isArabic);

  /// The strings for the locale above [context].
  static S of(BuildContext context) => S(Localizations.localeOf(context).languageCode == 'ar');

  final bool isArabic;

  String _(String en, String ar) => isArabic ? ar : en;

  // App
  String get appName => _('NASAQ', 'نسق');

  // Projects
  String get projectsTitle => _('Projects', 'المشاريع');
  String get projectsLead => _('Each project is a folder NASAQ works in.', 'كل مشروع مجلد يعمل فيه نسق.');
  String get createProject => _('Create project', 'إنشاء مشروع');
  String get openFolder => _('Open folder', 'فتح مجلد');
  String get noProjects => _('No projects yet', 'لا مشاريع بعد');
  String get noProjectsLead => _(
    'Create a project and NASAQ makes its folder, or open a folder you already have.',
    'أنشئ مشروعًا وسينشئ نسق مجلده، أو افتح مجلدًا موجودًا لديك.',
  );
  String get folderMissing => _('Folder not found', 'المجلد غير موجود');
  String get removeFromList => _('Remove from list', 'إزالة من القائمة');
  String removeProjectTitle(String name) => _('Remove «$name» from the list?', 'إزالة «$name» من القائمة؟');
  String get removeProjectBody => _('The folder and its files stay where they are.', 'يبقى المجلد وملفاته في مكانهم.');
  String get cancel => _('Cancel', 'إلغاء');
  String get projectName => _('Project name', 'اسم المشروع');
  String get folderOptional => _('Create inside (optional)', 'إنشاؤه داخل (اختياري)');
  String folderDefaultHint(String slug) => _(
    'The project gets its own folder, $slug, inside this one. Default: ~/NasaqProjects',
    'يحصل المشروع على مجلده الخاص $slug داخل هذا المجلد. الافتراضي: ~/NasaqProjects',
  );
  String get folderPath => _('Folder path', 'مسار المجلد');
  String get folderNotExist => _('This folder doesn\'t exist.', 'هذا المجلد غير موجود.');
  String get nameRequired => _('Give the project a name.', 'اكتب اسمًا للمشروع.');
  String get openProject => _('Open project', 'فتح المشروع');
  String get addFolder => _('Add folder', 'إضافة المجلد');
  String get chooseFolder => _('Choose…', 'اختيار…');
  String get useThisFolder => _('Use this folder', 'استخدام هذا المجلد');
  String get reload => _('Reload list', 'تحديث القائمة');
  String lastOpened(String when) => _('Opened $when', 'فُتح $when');
  String get neverOpened => _('Not opened yet', 'لم يُفتح بعد');
  String ago(int n, String unit) {
    if (!isArabic) return n <= 0 ? 'just now' : '$n $unit ago';
    final u = switch (unit) {
      'min' => 'دقيقة',
      'h' => 'ساعة',
      'd' => 'يوم',
      _ => unit,
    };
    return n <= 0 ? 'الآن' : 'قبل $n $u';
  }

  // Engine
  String get engineStarting => _('Starting the engine…', 'تشغيل المحرك…');
  String get engineNotFound => _('NASAQ engine not found', 'لم يُعثر على محرك نسق');
  String get engineStopped => _('The engine stopped', 'توقف المحرك');
  String engineExitCode(int code) => _('It exited with code $code.', 'خرج بالرمز $code.');
  String get engineHelp => _(
    'The app runs `nasaq serve --stdio`. Install nasaq, or set its path below or in NASAQ_BIN.',
    'يشغّل التطبيق `nasaq serve --stdio`. ثبّت nasaq، أو اكتب مساره أدناه أو في NASAQ_BIN.',
  );
  String get stderrTail => _('Last lines from the engine', 'آخر ما كتبه المحرك');
  String get restartEngine => _('Restart engine', 'إعادة تشغيل المحرك');
  String get enginePath => _('Engine path', 'مسار المحرك');
  String get enginePathHint =>
      _('Empty: NASAQ_BIN, then next to the app, then PATH', 'فارغ: NASAQ_BIN ثم بجانب التطبيق ثم PATH');
  String engineSource(String source) => switch (source) {
    'setting' => _('from this setting', 'من هذا الإعداد'),
    'env' => _('from NASAQ_BIN', 'من NASAQ_BIN'),
    'bundled' => _('next to the app', 'بجانب التطبيق'),
    _ => _('from PATH', 'من PATH'),
  };
  String get saveEnginePath => _('Save path', 'حفظ المسار');

  // Top bar and state
  String get stateIdle => _('Idle', 'جاهز');
  String get stateWorking => _('Working', 'يعمل');
  String get stateNeedsYou => _('Needs you', 'بانتظارك');
  String get stateFailed => _('Failed', 'فشل');
  String get allProjects => _('All projects', 'كل المشاريع');
  String get noModel => _('No model', 'لا نموذج');
  String get inspector => _('Inspector', 'التفاصيل');

  // Rail
  String get chat => _('Chat', 'المحادثة');
  String get board => _('Board', 'اللوحة');
  String get activity => _('Activity', 'النشاط');
  String get skills => _('Skills', 'المهارات');
  String get settings => _('Settings', 'الإعدادات');

  // Chat
  String get newConversation => _('New conversation', 'محادثة جديدة');
  String get conversations => _('Conversations', 'المحادثات');
  String get noConversations => _('No saved conversations', 'لا محادثات محفوظة');
  String requestsCount(int n) => _('$n requests', '$n طلبات');
  String get emptyChatTitle => _('What should NASAQ do?', 'ماذا تريد من نسق؟');
  String get emptyChatLead =>
      _('Describe a change, a question or a task in this folder.', 'صف تغييرًا أو سؤالًا أو مهمة في هذا المجلد.');
  String get composerHint => _('Ask NASAQ to do something…', 'اطلب من نسق شيئًا…');
  String get composerKeys => _('Enter to send · Shift+Enter for a new line', 'Enter للإرسال · Shift+Enter لسطر جديد');
  String get startRequest => _('Start request', 'بدء الطلب');
  String get queueRequest => _('Queue request', 'إضافة إلى الدور');
  String get stop => _('Stop', 'إيقاف');
  String get tokensTooltip =>
      _('Tokens in this conversation: sent ↑, received ↓', 'رموز هذه المحادثة: المرسلة ↑ والمستلمة ↓');
  String queuedCount(int n) => _('$n queued', '$n في الدور');

  // Attachments
  String get attachFiles => _('Attach files', 'إرفاق ملفات');
  String get removeAttachment => _('Remove', 'إزالة');
  String get attachByPath => _('Attach a file by path', 'إرفاق ملف بمساره');
  String get attachByPathShort => _('Attach by path', 'إرفاق بالمسار');
  String get attachFile => _('Attach file', 'إرفاق الملف');
  String get attachPathLead => _(
    'A full path, a path inside this project, ~/… or a file:// link. Quotes and a leading & are fine.',
    'مسار كامل، أو مسار داخل هذا المشروع، أو مسار يبدأ بـ ~/ أو رابط file://. لا بأس بعلامات الاقتباس وبـ & في أوله.',
  );
  String get attachPathHint => _('Type or paste a path, then press Enter', 'اكتب مسارًا أو الصقه ثم اضغط Enter');
  String get pathEmpty => _('Type the path of a file.', 'اكتب مسار ملف.');
  String get pathMissing => _('There is no file at this path.', 'لا يوجد ملف في هذا المسار.');
  String get pathFolder =>
      _('This is a folder. Attach the files in it instead.', 'هذا مجلد. أرفق الملفات التي فيه بدلًا منه.');
  String pathTooLarge(String size) =>
      _('This file is $size. Files can be up to 200 MB.', 'حجم هذا الملف $size، والحد 200 MB للملف.');
  String get pastedText => _('Pasted text', 'نص ملصوق');
  String moreLines(int n) => _('+$n lines', '+$n سطرًا');
  String get dropFiles => _('Drop files to attach them', 'أفلت الملفات لإرفاقها');
  String get dropFilesLead => _(
    'PDFs, images, documents, code or any other file. Files from outside the project are copied into it.',
    'ملفات PDF والصور والمستندات والشيفرة وأي ملف آخر. تُنسخ الملفات من خارج المشروع إليه.',
  );
  String get attachmentsKeys => _(
    'Enter to send · Shift+Enter for a new line · drop or paste files',
    'Enter للإرسال · Shift+Enter لسطر جديد · أفلت الملفات أو الصقها',
  );
  String get requestAttachKeys => _(
    'Drop or paste files: PDFs, images, documents. Intake reads each one.',
    'أفلت الملفات أو الصقها: PDF وصور ومستندات. يقرأ الاستلام كل ملف.',
  );
  String get showAll => _('Show all', 'عرض الكل');
  String get showLess => _('Show less', 'عرض أقل');

  // Sidebars
  String get collapseSidebar => _('Collapse sidebar', 'طي الشريط الجانبي');
  String get expandSidebar => _('Expand sidebar', 'توسيع الشريط الجانبي');
  String get resizeHint => _('Drag to resize · double-click to reset', 'اسحب لتغيير العرض · انقر مرتين للإعادة');
  String get recent => _('Recent', 'الأخيرة');

  // Editor: tabs, files and previews
  String get files => _('Files', 'الملفات');
  String get refreshFiles => _('Refresh files', 'تحديث الملفات');
  String get collapseAll => _('Collapse folders', 'طيّ المجلدات');
  String get folderEmpty => _('This folder is empty.', 'هذا المجلد فارغ.');
  String get folderTruncated => _('More files than NASAQ lists here.', 'ملفات أكثر مما يعرضه نسق هنا.');
  String get secretHint => _('A secret file: never previewed or sent.', 'ملف سري: لا يُعرض ولا يُرسل أبدًا.');
  String get ignoredHint => _('Left out by .gitignore', 'مستثنى في .gitignore');
  String get noTabs => _(
    'Open a file from the sidebar, or a view such as the Board or Settings.',
    'افتح ملفًا من الشريط الجانبي، أو عرضًا مثل اللوحة أو الإعدادات.',
  );
  String get closeTab => _('Close', 'إغلاق');
  String get closeOthers => _('Close others', 'إغلاق الأخرى');
  String get keepOpen => _('Keep open', 'إبقاؤه مفتوحًا');
  String get openFile => _('Open', 'فتح');
  String get openInSystemApp => _('Open in system app', 'فتح في تطبيق النظام');
  String get showInFolder => _('Show in folder', 'إظهار في المجلد');
  String get copyPath => _('Copy path', 'نسخ المسار');
  String get copyRelativePath => _('Copy relative path', 'نسخ المسار النسبي');
  String get showChat => _('Show chat (Ctrl+J)', 'إظهار المحادثة (Ctrl+J)');
  String get hideChat => _('Hide chat (Ctrl+J)', 'إخفاء المحادثة (Ctrl+J)');
  String get fileUnreadable => _('NASAQ couldn\'t read this file', 'تعذّر على نسق قراءة هذا الملف');
  String get readAgain => _('Read again', 'قراءة مجددًا');
  String get secretFile => _('A secret file', 'ملف سري');
  String get secretFileLead => _(
    'Your permission rules treat this file as a secret (keys, tokens), so NASAQ never shows or sends it.',
    'تعدّ قواعد الأذونات هذا الملف سريًا (مفاتيح، رموز)، لذلك لا يعرضه نسق ولا يرسله أبدًا.',
  );
  String fileTooLarge(String size) => _('Too large to preview ($size)', 'أكبر من أن يُعرض ($size)');
  String get fileTooLargeLead =>
      _('Open it in the app your system uses for it.', 'افتحه في التطبيق الذي يستخدمه نظامك له.');
  String get binaryFile => _('Not a text file', 'ليس ملفًا نصيًا');
  String binaryFileLead(String size) => _(
    'This file ($size) holds binary data NASAQ can\'t show here.',
    'يحوي هذا الملف ($size) بيانات ثنائية لا يستطيع نسق عرضها هنا.',
  );
  String get invalidJson => _('Not valid JSON, so it shows as text.', 'ليس JSON صالحًا، لذا يظهر نصًا.');
  String get formatted => _('Formatted', 'منسّق');
  String get preview => _('Preview', 'معاينة');
  String get table => _('Table', 'جدول');
  String get raw => _('Raw', 'كما هو');
  String get source => _('Source', 'المصدر');
  String get tree => _('Tree', 'شجرة');
  String get image => _('Image', 'صورة');
  String truncatedNote(String shown, String total) =>
      _('Showing the first $shown of $total.', 'يظهر أول $shown من $total.');
  String get loadMore => _('Load more', 'تحميل المزيد');
  String get imageUnreadable => _('This image can\'t be shown.', 'تعذّر عرض هذه الصورة.');
  String get zoomIn => _('Zoom in', 'تكبير');
  String get zoomOut => _('Zoom out', 'تصغير');
  String get fitToView => _('Fit to view', 'ملاءمة العرض');
  String pdfUnreadable(String why) => _('This PDF can\'t be shown: $why', 'تعذّر عرض ملف PDF هذا: $why');
  String get previousPage => _('Previous page', 'الصفحة السابقة');
  String get nextPage => _('Next page', 'الصفحة التالية');
  String pageOf(int page, int pages) => _('Page $page of $pages', 'الصفحة $page من $pages');

  // Rules
  String get rules => _('Rules', 'القواعد');
  String get rulesLead => _(
    'What NASAQ follows: your defaults for every project, and this project\'s own files on top.',
    'ما يلتزم به نسق: إعداداتك الافتراضية لكل المشاريع، وملفات هذا المشروع فوقها.',
  );
  String get rulesDefaultsLead => _(
    'Read in every project, before its own files. Beside your config.json.',
    'تُقرأ في كل مشروع قبل ملفاته الخاصة. بجانب ملف config.json.',
  );
  String get rulesProjectLayerLead => _(
    'Added to your defaults; where they differ, the project\'s wins.',
    'تُضاف إلى إعداداتك الافتراضية؛ وحين تختلف يغلب المشروع.',
  );
  String get inheritsDefaults => _('Inherits defaults', 'يرث الافتراضي');
  String get customised => _('Customised', 'مخصَّص');
  String get ignoresDefaults => _('Ignores defaults', 'يتجاهل الافتراضي');
  String get ignoresDefaultsLead => _(
    'This project ignores your default permission rules (`inherit = false`). Turn on "Use my default permission rules" in Settings to add them back.',
    'يتجاهل هذا المشروع قواعد الأذونات الافتراضية (`inherit = false`). شغّل «استخدام قواعد الأذونات الافتراضية» في الإعدادات لإعادتها.',
  );
  String get inheritsInstructionsLead => _(
    'This project has no NASAQ.md of its own, so NASAQ follows your default instructions here. Customise it to add what is true for this project.',
    'ليس لهذا المشروع ملف NASAQ.md خاص، لذا يتبع نسق تعليماتك الافتراضية هنا. خصّصه لتضيف ما يخص هذا المشروع.',
  );
  String get inheritsPolicyLead => _(
    'This project has no permission rules of its own, so your default rules apply. Customise them to allow or deny more here.',
    'ليس لهذا المشروع قواعد أذونات خاصة، لذا تنطبق قواعدك الافتراضية. خصّصها لتسمح أو تمنع المزيد هنا.',
  );
  String get defaultInstructionsMissing => _(
    'You have no default instructions yet. What you write here is read in every project.',
    'ليس لديك تعليمات افتراضية بعد. ما تكتبه هنا يُقرأ في كل مشروع.',
  );
  String get defaultPolicyMissing => _(
    'You have no default permission rules yet; only the built-in ones apply. Rules here apply in every project.',
    'ليس لديك قواعد أذونات افتراضية بعد؛ تنطبق القواعد المدمجة فقط. القواعد هنا تنطبق في كل مشروع.',
  );
  String noDefaultYet(String name) =>
      _('Create your default $name first to copy it.', 'أنشئ ملف $name الافتراضي أولًا لتنسخه.');
  String get customiseFromDefaults => _('Customise from defaults', 'تخصيص من الافتراضي');
  String get startFromScratch => _('Start from scratch', 'البدء من الصفر');
  String get createFromStarter => _('Create from starter', 'إنشاء من القالب');
  String get useDefaultsInstead => _('Use defaults instead', 'استخدام الافتراضي بدلًا منه');
  String useDefaultsTitle(String name) =>
      _('Use your defaults instead of this $name?', 'استخدام الافتراضي بدلًا من $name هذا؟');
  String useDefaultsBody(String path) => _(
    'This deletes $path. The project then follows your defaults again.',
    'يحذف هذا $path، ثم يتبع المشروع إعداداتك الافتراضية من جديد.',
  );
  String get deleteAndInherit => _('Delete file and use defaults', 'حذف الملف واستخدام الافتراضي');
  String get rulesInstructions => _('Instructions', 'التعليمات');
  String get rulesInstructionsLead => _(
    'NASAQ reads these at the start of every request. NASAQ.md is the main one; AGENTS.md and CLAUDE.md are read too.',
    'يقرأها نسق في بداية كل طلب. NASAQ.md هو الأساسي، ويُقرأ AGENTS.md وCLAUDE.md أيضًا.',
  );
  String get rulesPolicy => _('Permission rules', 'قواعد الأذونات');
  String get rulesPolicyLead => _(
    'Which tools and commands run without asking, need approval, or are never allowed.',
    'أي الأدوات والأوامر تعمل دون سؤال، وأيها يحتاج موافقتك، وأيها ممنوع دائمًا.',
  );
  String get rulesProject => _('Project file', 'ملف المشروع');
  String get rulesProjectLead => _('The project\'s name and id.', 'اسم المشروع ومعرّفه.');
  String get inUse => _('In use', 'مُستخدم');
  String get notCreated => _('Not created', 'غير موجود');
  String get tooLong => _('Too long', 'طويل جدًا');
  String get tooLongDetail =>
      _('NASAQ reads the first 20,000 characters of this file.', 'يقرأ نسق أول 20,000 حرف فقط من هذا الملف.');
  String get createFile => _('Create', 'إنشاء');
  String get editFile => _('Edit', 'تعديل');
  String get saveFile => _('Save', 'حفظ');
  String get discardChanges => _('Discard changes', 'تجاهل التغييرات');
  String get saved => _('Saved', 'تم الحفظ');
  String get unsaved => _('Unsaved changes', 'تغييرات غير محفوظة');
  String get selectRule => _('Choose a file to view or edit it.', 'اختر ملفًا لعرضه أو تعديله.');
  String get readOnlyFile => _('Managed by NASAQ: read only here.', 'يديره نسق: للقراءة فقط هنا.');
  String get working => _('Working', 'يعمل');
  String get tasks => _('Tasks', 'المهام');
  String retrying(int attempt, int secs) =>
      _('Retrying in ${secs}s (attempt $attempt)', 'إعادة المحاولة بعد $secs ث (المحاولة $attempt)');
  String worked(String d) => _('Worked $d', 'عمل $d');

  /// "12s", "2m 05s" / "12 ث", "2 د 05 ث".
  String duration(Duration d) {
    final s = d.inSeconds;
    if (s < 60) return _('${s}s', '$s ث');
    final m = d.inMinutes;
    final r = (s % 60).toString().padLeft(2, '0');
    return _('${m}m ${r}s', '$m د $r ث');
  }

  String lines(int n) => _(n == 1 ? '1 line' : '$n lines', n == 1 ? 'سطر واحد' : '$n أسطر');
  String get outcomeStopped => _('Stopped', 'أُوقف');
  String get outcomeFailed => _('Failed', 'فشل');
  String get outcomeMaxTurns => _('Stopped at the turn limit', 'توقف عند حد الأدوار');
  String get outcomeRepeated => _('Stopped after repeated failures', 'توقف بعد إخفاقات متكررة');
  String get running => _('Running', 'قيد التشغيل');

  // Approval
  String get approvalTitle => _('NASAQ wants to do this', 'يريد نسق فعل هذا');
  String get approveOnce => _('Yes', 'نعم');
  String get approveAlways => _('Yes, don\'t ask again this session', 'نعم، ولا تسأل مجددًا في هذه الجلسة');
  String get denyWithFeedback => _('No, and tell NASAQ what to do instead', 'لا، وأخبر نسق بما يفعله بدلًا من ذلك');
  String get feedbackHint => _('What should NASAQ do instead? (optional)', 'ماذا يفعل نسق بدلًا من ذلك؟ (اختياري)');
  String get sendDenial => _('Deny and send', 'رفض وإرسال');
  String get approvedOnce => _('Approved once', 'وُوفق عليه مرة');
  String get approvedAlways => _('Approved for this session', 'وُوفق عليه لهذه الجلسة');
  String get denied => _('Denied', 'رُفض');

  // Inspector
  String get selectStep => _('Select a tool step to see its output.', 'اختر خطوة لترى مخرجاتها.');
  String get output => _('Output', 'المخرجات');
  String get noOutput => _('No output.', 'لا مخرجات.');
  String get succeeded => _('Succeeded', 'نجح');
  String get closeInspector => _('Close inspector', 'إغلاق التفاصيل');
  String get openInspector => _('Open inspector', 'فتح التفاصيل');
  String get copyOutput => _('Copy output', 'نسخ المخرجات');

  // Activity
  String get activityLead => _(
    'Everything recorded in this folder, oldest first. New events appear as they happen.',
    'كل ما سُجّل في هذا المجلد، الأقدم أولًا. تظهر الأحداث الجديدة فور وقوعها.',
  );
  String get live => _('Live', 'مباشر');

  // Board
  String get boardLead => _(
    'The pipeline for this project. Drag a stage to move it; scroll to zoom, drag the background to pan.',
    'مسار العمل في هذا المشروع. اسحب مرحلة لتحريكها؛ مرّر للتكبير واسحب الخلفية للتنقل.',
  );
  String get runTestStage => _('Run test stage', 'تشغيل مرحلة الاختبار');
  String get fitBoard => _('Fit to view', 'ملاءمة العرض');
  String get noStages => _('The engine lists no stages yet.', 'لا يعرض المحرك أي مراحل بعد.');
  String get notBuiltYet => _('Not built yet', 'لم تُبنَ بعد');
  String get stageIdle => _('Not run yet', 'لم تُشغَّل بعد');
  String get stageDone => _('Done', 'اكتملت');
  String get stageNeedsInput => _('Needs input', 'تحتاج إلى مدخلات');
  String get stageSentBack => _('Sent back', 'أُعيدت');
  String stepOf(int step, int total) => _('Step $step of $total', 'الخطوة $step من $total');
  String gateAfter(String gate) => _('Gate $gate after this stage', 'البوابة $gate بعد هذه المرحلة');
  String get noGate => _('No gate', 'دون بوابة');
  String get consumes => _('Consumes', 'تستهلك');
  String get produces => _('Produces', 'تُنتج');
  String get gate => _('Gate', 'البوابة');
  String get nothing => _('Nothing', 'لا شيء');
  String get lastRun => _('Last run', 'آخر تشغيل');
  String get noRunYet => _('Not run since the app opened.', 'لم تُشغَّل منذ فتح التطبيق.');
  String get artifacts => _('Artifacts', 'الملفات الناتجة');
  String get questions => _('Questions', 'الأسئلة');
  String runId(String id) => _('Run $id', 'التشغيل $id');
  String get selectStageHint =>
      _('Select a stage to see what it consumes and produces.', 'اختر مرحلة لترى ما تستهلكه وما تُنتجه.');
  String get stageDetails => _('Stage', 'المرحلة');
  String get minimapHint => _('Overview: click to move the view there', 'نظرة عامة: انقر لنقل العرض إلى هناك');

  // Roles
  String get roles => _('Roles', 'الأدوار');
  String get rolesLead => _(
    'Each role is an agent in the pipeline. Choose the model it uses here; NASAQ checks the choice and says which model runs now.',
    'كل دور وكيل في مسار العمل. اختر النموذج الذي يستخدمه هنا؛ يتحقق نسق من اختيارك ويبيّن أي نموذج يعمل الآن.',
  );
  String get saveChangesFor => _('Save changes for', 'حفظ التغييرات لـ');
  String get scopeProject => _('This project', 'هذا المشروع');
  String get scopeGlobal => scopeDefaults;
  String sourceLabel(String source) => switch (source) {
    'project' => scopeProject,
    'global' => _('Your defaults', 'الافتراضي لديك'),
    'default' => _('Role default', 'افتراضي الدور'),
    'fallback' => _('Connected default', 'المزوّد الافتراضي المتصل'),
    'request' => _('This run only', 'لهذا التشغيل فقط'),
    'auto' => _('Chosen by NASAQ', 'اختاره نسق'),
    _ => source,
  };
  String get setTo => _('Set to', 'المُعيَّن');
  String get usesNow => _('Uses now', 'يستخدم الآن');
  String throughRoute(String route) => _('through route:$route', 'عبر route:$route');
  String get roleNotBuilt => _('Runs once its stage is built', 'يعمل حين تُبنى مرحلته');
  String get changeModel => _('Change model', 'تغيير النموذج');
  String useDefault(String binding) => binding.isEmpty
      ? _('Use default', 'استخدام الافتراضي')
      : _('Use default ($binding)', 'استخدام الافتراضي ($binding)');
  String get clearRoute => _('Clear route', 'إلغاء تعيين المسار');
  String get menuRoutes => _('Routes', 'المسارات');
  String get menuModels => _('Models', 'النماذج');
  String get noReachableModels =>
      _('No models listed. Connect a provider in Settings.', 'لا نماذج. اربط مزوّدًا من الإعدادات.');
  String get noRoles => _('The engine lists no roles yet.', 'لا يعرض المحرك أي أدوار بعد.');
  String get routes => _('Routes', 'المسارات');
  String get routesLead => _(
    'A role set to `route:fast` uses whatever model the route points at, so one change here moves every role on it.',
    'الدور المعيَّن على `route:fast` يستخدم النموذج الذي يشير إليه المسار، فتغيير واحد هنا ينقل كل الأدوار عليه.',
  );
  String get notSet => _('Not set', 'غير معيَّن');
  String get settingBudgetCap => _('AI cost cap per request', 'سقف تكلفة الذكاء الاصطناعي لكل طلب');
  String get settingBudgetCapLead => _(
    'With a cap, gate G2 approves itself when every brick is priced and the estimate fits. Without one, G2 waits for you.',
    'مع وجود سقف، توافق البوابة G2 تلقائيًا حين تُسعَّر كل اللبنات ويقع التقدير ضمنه. بدونه تنتظرك G2.',
  );
  String get noCapSet => _('No cap: G2 waits for you', 'بلا سقف: تنتظرك G2');
  String get setCap => _('Set cap', 'تعيين السقف');
  String get routeNoModel => _('No connected model can run this route.', 'لا يوجد نموذج متصل يمكنه تشغيل هذا المسار.');
  String get routeStrategy => _('Fill unset routes by', 'املأ المسارات غير المعيَّنة حسب');
  String get routeStrategyLead => _(
    'NASAQ fills a route you haven\'t set from your connected models, whether they are all one provider, local, or a mix. A route you set always wins.',
    'يملأ نسق أي مسار لم تعيّنه من نماذجك المتصلة، سواء كانت من مزوّد واحد أو محلية أو مزيجًا. المسار الذي تعيّنه يفوز دائمًا.',
  );
  String strategyLabel(String s) => switch (s) {
    'quality' => _('Best of each tier', 'الأفضل في كل فئة'),
    'cost' => _('Cheapest of each tier', 'الأرخص في كل فئة'),
    'local' => _('Local models only', 'النماذج المحلية فقط'),
    'off' => _('Don\'t fill', 'لا تملأ'),
    _ => s,
  };
  String tryRole(String name) => _('Try $name', 'جرّب «$name»');
  String get tryRoleLead => _(
    'NASAQ sends the text to the role\'s model and checks the answer against the role\'s schema, retrying with the errors.',
    'يرسل نسق النص إلى نموذج الدور ويتحقق من الإجابة وفق مخطط الدور، ويعيد المحاولة مع الأخطاء.',
  );
  String get roleInputHint => _('Text for the role to read', 'نص ليقرأه الدور');
  String get runTestRole => _('Run test role', 'تشغيل الدور التجريبي');
  String runRole(String name) => _('Run $name', 'تشغيل $name');
  String get roleStarting => _('Starting the role…', 'بدء الدور…');
  String attemptOf(int attempt, int max) => _('Attempt $attempt of $max', 'المحاولة $attempt من $max');
  String rejectedAttempt(int attempt) => _(
    'Attempt $attempt didn\'t match the schema. NASAQ sent these errors back to the model:',
    'لم تطابق المحاولة $attempt المخطط. أعاد نسق هذه الأخطاء إلى النموذج:',
  );
  String get roleDone => _('Done', 'اكتمل');
  String get roleFailed => _('Failed', 'فشل');
  String get usedModel => _('Model', 'النموذج');
  String attempts(int n) => _(n == 1 ? '1 attempt' : '$n attempts', n == 1 ? 'محاولة واحدة' : '$n محاولات');
  String skipped(String why) => _('Skipped $why', 'تُخطّي $why');

  // In-app notices
  String alertApproval(String tool, String subject) =>
      _('NASAQ needs your approval: $tool $subject', 'ينتظر نسق موافقتك: $tool $subject');
  String get alertRequestDone => _('Request finished', 'انتهى الطلب');
  String get alertRequestStopped => _('Request stopped', 'أُوقف الطلب');
  String alertRequestFailed(String? error) => error == null || error.isEmpty
      ? _('Request failed', 'فشل الطلب')
      : _('Request failed: $error', 'فشل الطلب: $error');
  String alertStage(String title, String status) => '$title: $status';
  String get openChat => _('Open chat', 'فتح المحادثة');
  String get openBoard => _('Open board', 'فتح اللوحة');
  String get allKinds => _('All', 'الكل');
  String get noEvents =>
      _('No events yet. Start a request and its steps show up here.', 'لا أحداث بعد. ابدأ طلبًا وستظهر خطواته هنا.');

  // Skills
  String get skillsLead =>
      _('Skills NASAQ can use in this project.', 'المهارات التي يستطيع نسق استخدامها في هذا المشروع.');
  String get noSkills => _('No skills found.', 'لا مهارات.');

  // Capabilities, connections and privacy
  String get capabilities => _('Capabilities', 'القدرات');
  String get capabilitiesLead => _(
    'What the skills can do here, how NASAQ does each one, and which services they connect to.',
    'ما تستطيع المهارات فعله هنا، وكيف ينفّذ نسق كلًّا منها، وبأي خدمات تتصل.',
  );
  String get privacy => _('Privacy', 'الخصوصية');
  String get privacyLead => _(
    'Whether this project\'s data may go to a cloud service or model.',
    'هل يجوز أن تذهب بيانات هذا المشروع إلى خدمة أو نموذج سحابي.',
  );
  String cloudChoice(String v) => switch (v) {
    'never' => _('Never', 'أبدًا'),
    'ask' => _('Ask first', 'اسأل أولًا'),
    'allow' => _('Allow', 'اسمح'),
    _ => v,
  };
  String cloudExplain(String v) => switch (v) {
    'never' => _('Nothing leaves this computer.', 'لا يغادر شيء هذا الجهاز.'),
    'ask' => _(
      'NASAQ asks before sending data to a cloud service or model.',
      'يسألك نسق قبل أن يرسل بيانات إلى خدمة أو نموذج سحابي.',
    ),
    'allow' => _('Cloud services and models run like local ones.', 'تعمل الخدمات والنماذج السحابية كالمحلية.'),
    _ => '',
  };
  String get capabilityList => _('What the skills can do', 'ما تستطيع المهارات فعله');
  String get capabilityListLead => _(
    'NASAQ picks a method for each: local before self-hosted before cloud, free before paid. Pin one to always use it when it can run.',
    'يختار نسق طريقة لكل قدرة: المحلية قبل خادمك قبل السحابية، والمجانية قبل المدفوعة. ثبّت طريقة ليستخدمها دائمًا حين يمكن تشغيلها.',
  );
  String get noCapabilities => _(
    'No capabilities installed. `scripts/install` copies the built-in skills.',
    'لا قدرات مثبّتة. ينسخ `scripts/install` المهارات المدمجة.',
  );
  String effectLabel(String effect) => effect == 'read' ? _('Reads', 'تقرأ') : _('Makes files', 'تنشئ ملفات');
  String runLabel(String run) => switch (run) {
    'local' => _('Local', 'محلي'),
    'self' => _('Self-hosted', 'على خادمك'),
    'cloud' => _('Cloud', 'سحابي'),
    _ => run,
  };
  String methodKind(String kind) => switch (kind) {
    'tool' => _('Script', 'برنامج نصي'),
    'service' => _('Service', 'خدمة'),
    'mcp' => _('MCP server', 'خادم MCP'),
    'model' => _('Model', 'نموذج'),
    'instructions' => _('Instructions', 'تعليمات'),
    'chain' => _('Chain', 'سلسلة'),
    _ => kind,
  };
  String get usesNowLabel => _('Uses now', 'يستخدم الآن');
  String get cantRunHere => _('Can\'t run here', 'لا يمكن تشغيلها هنا');
  String get showMethods => _('Show methods', 'عرض الطرق');
  String get hideMethods => _('Hide methods', 'إخفاء الطرق');
  String get methods => _('Methods', 'الطرق');
  String needsModel(String ability) => _('Needs a model for `$ability`', 'تحتاج نموذجًا لـ `$ability`');
  String usesConnection(String name) => _('Uses the connection $name', 'تستخدم الاتصال $name');
  String get chainSteps => _('Steps', 'الخطوات');
  String goodFor(String what) => _('Good for: $what', 'مناسبة لـ: $what');
  String get chainOnly => _('Only inside a chain', 'داخل سلسلة فقط');
  String get pinMethod => _('Pin', 'تثبيت');
  String get unpinMethod => _('Unpin', 'إلغاء التثبيت');
  String pinnedTo(String method) => _('Pinned: $method', 'مثبّتة: $method');
  String inheritsPin(String method) => _('Inherits pin: $method', 'ترث التثبيت: $method');
  String get connections => _('Connections', 'الاتصالات');
  String get connectionsLead => _(
    'Services and MCP servers the skills can use, for every project. Keys stay in the OS keychain.',
    'الخدمات وخوادم MCP التي تستطيع المهارات استخدامها، لكل المشاريع. تبقى المفاتيح في سلسلة مفاتيح النظام.',
  );
  String get noConnections => _('No installed skill needs a connection.', 'لا تحتاج أي مهارة مثبّتة إلى اتصال.');
  String connectionKind(String kind) => kind == 'mcp' ? _('MCP server', 'خادم MCP') : _('Service', 'خدمة');
  String get connectedLabel => _('Connected', 'متصل');
  String get notConnectedLabel => _('Not connected', 'غير متصل');
  String get connect => _('Connect', 'اتصال');
  String get saveChanges => _('Save changes', 'حفظ التغييرات');
  String get removeConnection => _('Remove', 'إزالة');
  String removeConnectionTitle(String name) => _('Remove $name?', 'إزالة $name؟');
  String get removeConnectionBody => _(
    'NASAQ forgets this connection and deletes its secrets from the OS keychain. Methods that use it stop running until you connect it again.',
    'ينسى نسق هذا الاتصال ويحذف أسراره من سلسلة مفاتيح النظام. تتوقف الطرق التي تستخدمه حتى تتصل به مجددًا.',
  );
  String get removeConnectionConfirm => _('Remove connection', 'إزالة الاتصال');
  String get secretSaved => _(
    'Saved in the OS keychain. Type it again to save changes.',
    'محفوظ في سلسلة مفاتيح النظام. اكتبه مجددًا لحفظ التغييرات.',
  );
  String connectionSaved(String name) => _('$name connected.', 'تم الاتصال بـ $name.');
  String get testConnection => _('Test', 'اختبار');
  String get testingConnection => _('Testing…', 'جارٍ الاختبار…');
  String toolCount(int n) => _(n == 1 ? '1 tool' : '$n tools', n == 1 ? 'أداة واحدة' : 'الأدوات: $n');
  String get toolsWrittenToSummary => _(
    'Its tools are now in the capability\'s summary, so the model knows what it can call.',
    'صارت أدواته في وصف القدرة، فيعرف النموذج ما يستطيع استدعاءه.',
  );

  // Toolchain: Hiraf, installs, pins and MCP imports
  String get toolchain => _('Toolchain', 'العُدّة');
  String get toolchainLead => _(
    'The Hiraf NASAQ can use here: install them, turn them on or off, pin versions and import MCP servers.',
    'الحِرَف التي يستطيع نسق استخدامها هنا: ثبّتها، وشغّلها أو أوقفها، وثبّت إصداراتها، واستورد خوادم MCP.',
  );
  String get installedHiraf => _('Installed Hiraf', 'الحِرَف المثبّتة');
  String get installedHirafLead => _(
    'An off Hirfa stays installed but gives NASAQ nothing. This project\'s choice wins over the one for all projects.',
    'تبقى الحِرفة المتوقفة مثبّتة لكنها لا تقدّم لنسق شيئًا. يغلب اختيار هذا المشروع على اختيار كل المشاريع.',
  );
  String get noHiraf => _(
    'No Hiraf installed. Install one below, or run `scripts/install` for the built-in ones.',
    'لا حِرَف مثبّتة. ثبّت واحدة أدناه، أو شغّل `scripts/install` للحِرَف المدمجة.',
  );
  String hirfaSource(String source) => switch (source) {
    'project' => _('This project', 'هذا المشروع'),
    'env' => _('NASAQ_HIRAF', 'NASAQ_HIRAF'),
    _ => _('Library', 'المكتبة'),
  };
  String get onOffAppliesTo => _('On and off apply to', 'التشغيل والإيقاف ينطبقان على');
  String get scopeAllProjects => _('All projects', 'كل المشاريع');
  String get scopeLibrary => _('Library (all projects)', 'المكتبة (كل المشاريع)');
  String hirfaSwitch(String name) => _('$name on or off', 'تشغيل $name أو إيقافها');
  String get hirfaOffHere => _('Off in this project', 'متوقفة في هذا المشروع');
  String get hirfaOffEverywhere => _('Off for all projects', 'متوقفة في كل المشاريع');
  String get hirfaOnHere =>
      _('On in this project, though off for all projects', 'تعمل في هذا المشروع رغم توقفها في كل المشاريع');
  String get hirfaOffProvidesNothing => _(
    'Off: its skills, capabilities and connections aren\'t used.',
    'متوقفة: لا تُستخدم مهاراتها وقدراتها واتصالاتها.',
  );
  String pinnedBadge(String version) => _('Pinned $version', 'مثبّتة على $version');
  String get packagesReady => _('Packages ready', 'الحزم جاهزة');
  String get packagesNotPrepared => _('Packages not prepared', 'الحزم غير مجهّزة');
  String get preparePackages => _('Prepare packages', 'تجهيز الحزم');
  String get preparingPackages => _('Preparing packages…', 'جارٍ تجهيز الحزم…');
  String packagesFailed(String names) => _('Didn\'t install: $names', 'لم تُثبَّت: $names');
  String packagesPreparedIn(int secs) => _('Prepared in ${secs}s.', 'جُهّزت في $secs ث.');

  String get otherVersions => _('Also installed:', 'مثبّت أيضًا:');
  String get hirfaActions => _('Versions and removal', 'الإصدارات والإزالة');
  String pinVersion(String version) => _('Pin $version', 'تثبيت $version');
  String get pinNewest => _('Pin newest', 'تثبيت الأحدث');
  String get unpinHirfa => _('Unpin', 'إلغاء التثبيت');
  String removeVersion(String version) => _('Remove $version', 'إزالة $version');
  String get removeAllVersions => _('Remove all versions', 'إزالة كل الإصدارات');
  String get removeFromProject => _('Remove from this project', 'إزالة من هذا المشروع');
  String removeHirfaTitle(String name) => _('Remove $name?', 'إزالة $name؟');
  String get removeHirfaBody => _('NASAQ deletes this folder and everything in it:', 'يحذف نسق هذا المجلد وكل ما فيه:');
  String get deleteFolder => _('Delete folder', 'حذف المجلد');
  String removedFolders(int n) => _(n == 1 ? 'Deleted 1 folder.' : 'Deleted $n folders.', 'حُذفت المجلدات: $n.');
  String get installHirfa => _('Install a Hirfa', 'تثبيت حِرفة');
  String get installHirfaLead => _(
    'From a folder, a `.zip` file or a Git URL. NASAQ shows what it provides and needs before anything is installed.',
    'من مجلد أو ملف `.zip` أو رابط Git. يعرض نسق ما تقدّمه وما تحتاجه قبل تثبيت أي شيء.',
  );
  String get hirfaSourceLabel => _('Folder, .zip or Git URL', 'مجلد أو ملف .zip أو رابط Git');
  String get chooseFolderButton => _('Choose folder…', 'اختيار مجلد…');
  String get chooseZip => _('Choose .zip…', 'اختيار ملف .zip…');
  String get chooseJson => _('Choose .json…', 'اختيار ملف .json…');
  String get installTo => _('Install to', 'التثبيت في');
  String get sourceRequired =>
      _('Write a folder path, a .zip file or a Git URL.', 'اكتب مسار مجلد أو ملف .zip أو رابط Git.');
  String get showWhatItInstalls => _('Show what it installs', 'عرض ما ستثبّته');
  String get readingSource => _('Reading…', 'جارٍ القراءة…');
  String get providesLabel => _('Provides', 'تقدّم');
  String get needsLabel => _('Needs', 'تحتاج');
  String get usesConnectionsLabel => _('Connects to', 'تتصل بـ');
  String get destinationLabel => _('Installs to', 'تُثبَّت في');
  String get providesNothing => _('Nothing NASAQ can use yet.', 'لا شيء يستطيع نسق استخدامه بعد.');
  String get importedManifest => _(
    'Made from SKILL.md folders: it has no hirfa.toml of its own.',
    'مصنوعة من مجلدات SKILL.md: ليس لها ملف hirfa.toml خاص بها.',
  );
  String get usesCloudWarning => _(
    'Some of its methods run in the cloud. When they run, data from this project leaves this computer, as Privacy allows.',
    'تعمل بعض طرقها في السحابة. حين تعمل تغادر بيانات من هذا المشروع هذا الجهاز، بحسب ما تسمح به الخصوصية.',
  );
  String alreadyInstalled(String id, String version) =>
      _('$id $version is already installed there.', '$id $version مثبّتة هناك بالفعل.');
  String get replaceInstalled => _('Replace installed version', 'استبدال الإصدار المثبّت');
  String installAction(String id, String version) => _('Install $id $version', 'تثبيت $id $version');
  String installedSnack(String id, String version) => _('Installed $id $version.', 'ثُبّتت $id $version.');
  String get pinnedVersions => _('Pinned versions', 'الإصدارات المثبّتة');
  String get pinnedVersionsLead => _(
    'Check that every version this project pins in `.nasaq/hiraf.lock` is installed and unchanged.',
    'تحقّق من أن كل إصدار يثبّته هذا المشروع في `.nasaq/hiraf.lock` مثبّت ولم يتغيّر.',
  );
  String get checkPins => _('Check pins', 'التحقق من التثبيت');
  String get noPins => _('This project pins no versions.', 'لا يثبّت هذا المشروع أي إصدار.');
  String pinState(String state) => switch (state) {
    'ok' => _('Unchanged', 'لم يتغيّر'),
    'missing' => _('Not installed', 'غير مثبّت'),
    'changed' => _('Changed since pinned', 'تغيّر منذ التثبيت'),
    _ => _('Can\'t be read', 'تتعذّر قراءته'),
  };
  String get importMcp => _('Import MCP servers', 'استيراد خوادم MCP');
  String get importMcpLead => _(
    'Paste the JSON from Claude Desktop, Claude Code, Cursor or VS Code, or choose the file. Each server becomes a Hirfa; secret values go to the OS keychain, never into a file.',
    'الصق JSON من Claude Desktop أو Claude Code أو Cursor أو VS Code، أو اختر الملف. يصير كل خادم حِرفة، وتذهب القيم السرية إلى سلسلة مفاتيح النظام لا إلى ملف.',
  );
  String get importTo => _('Import to', 'الاستيراد إلى');
  String get importServers => _('Import servers', 'استيراد الخوادم');
  String get pasteConfigFirst => _('Paste a config or choose a .json file.', 'الصق إعدادًا أو اختر ملف .json.');
  String readFileFailed(String why) => _('Couldn\'t read that file: $why', 'تعذّرت قراءة الملف: $why');
  String get noServersImported => _('That config has no servers.', 'لا خوادم في هذا الإعداد.');
  String transportLabel(String t) => t == 'http' ? _('HTTP', 'HTTP') : _('Local process', 'عملية محلية');
  String needsFields(String fields) => _('Needs: $fields', 'يحتاج: $fields');
  String keptInKeychain(String fields) =>
      _('Kept in the OS keychain: $fields', 'محفوظ في سلسلة مفاتيح النظام: $fields');
  String get setUpConnection => _('Set up', 'إعداد');
  String setUpTitle(String name) => _('Set up $name', 'إعداد $name');
  String get abilityModels => _('Models for abilities', 'نماذج القدرات');
  String get abilityModelsLead => _(
    'Model steps ask for an ability, never a model name. Unset: the session\'s model when it can, else a connected model that can (local first).',
    'تطلب خطوات النماذج قدرةً لا اسم نموذج. إن لم يُعيَّن: نموذج الجلسة إن استطاع، وإلا نموذج متصل يستطيع (المحلي أولًا).',
  );
  String abilityLabel(String ability) => switch (ability) {
    'vision' => _('Vision', 'الرؤية'),
    'image' => _('Images', 'الصور'),
    'text' => _('Text', 'النص'),
    'embed' => _('Embeddings', 'التضمين'),
    _ => ability,
  };
  String abilityLead(String ability) => switch (ability) {
    'vision' => _('Looks at pictures and pages.', 'ينظر في الصور والصفحات.'),
    'image' => _('Makes pictures.', 'يُنشئ الصور.'),
    'text' => _('Reads and writes text.', 'يقرأ النص ويكتبه.'),
    'embed' => _('Turns text into vectors for search.', 'يحوّل النص إلى متجهات للبحث.'),
    _ => '',
  };
  String get clearModel => _('Clear', 'إلغاء التعيين');

  // Settings in two layers
  String get scopeDefaults => _('Defaults (all projects)', 'الافتراضي (كل المشاريع)');
  String get layersTitle => _('Defaults and this project', 'الافتراضي وهذا المشروع');
  String get layersLead => _(
    'Your defaults apply to every project. A project inherits each one, or sets its own.',
    'تنطبق إعداداتك الافتراضية على كل المشاريع. يرث المشروع كلًّا منها أو يضبط قيمته الخاصة.',
  );
  String get defaultsScopeLead => _(
    'Changes here apply to every project that doesn\'t set its own.',
    'تنطبق التغييرات هنا على كل مشروع لا يضبط قيمته الخاصة.',
  );
  String get projectScopeLead => _(
    'Changes here apply to this project only. New sessions use them; the open one keeps going.',
    'تنطبق التغييرات هنا على هذا المشروع فقط. تستخدمها الجلسات الجديدة، وتستمر الجلسة المفتوحة كما هي.',
  );
  String get notAProject => _(
    'This folder isn\'t a project, so it can\'t have its own provider and model. Add it as a project from the projects screen, or change your defaults.',
    'هذا المجلد ليس مشروعًا، فلا يمكن أن يكون له مزوّد ونموذج خاصان. أضفه مشروعًا من شاشة المشاريع، أو غيّر إعداداتك الافتراضية.',
  );
  String get settingStartMode => _('Start mode', 'وضع البدء');
  String get settingStartModeLead =>
      _('The permission mode a new session starts in.', 'وضع الأذونات الذي تبدأ به الجلسة الجديدة.');
  String get settingProvider => _('Provider', 'المزوّد');
  String get settingProviderLead => _('Which connected provider NASAQ uses.', 'أي مزوّد متصل يستخدمه نسق.');
  String get settingModel => _('Model', 'النموذج');
  String get settingModelLead => _('Choose a provider first.', 'اختر مزوّدًا أولًا.');
  String settingModelOf(String provider) => _('A model from $provider.', 'نموذج من $provider.');
  String get settingInheritRules => _('Use my default permission rules', 'استخدام قواعد الأذونات الافتراضية');
  String get settingInheritRulesOn =>
      _('This project\'s rules add to your defaults.', 'تُضاف قواعد هذا المشروع إلى قواعدك الافتراضية.');
  String get settingInheritRulesOff => _(
    'This project uses only its own rules (and the built-in ones).',
    'يستخدم هذا المشروع قواعده الخاصة فقط (والقواعد المدمجة).',
  );
  String get inheritsLabel => _('Inherits:', 'يرث:');
  String notSetBuiltIn(String v) => _('Not set (built in: $v)', 'غير معيَّن (المدمج: $v)');
  String get notSetValue => _('Not set', 'غير معيَّن');
  String get useBuiltIn => _('Use built-in', 'استخدام المدمج');
  String get customise => _('Customise', 'تخصيص');
  String get change => _('Change', 'تغيير');
  String get chooseModel => _('Choose a model', 'اختر نموذجًا');
  String get savedIn => _('Saved in', 'محفوظ في');
  String get thisSession => _('This session', 'هذه الجلسة');
  String get thisSessionLead => _(
    'What the open session uses now. It doesn\'t change your defaults or the project\'s settings.',
    'ما تستخدمه الجلسة المفتوحة الآن. لا يغيّر إعداداتك الافتراضية ولا إعدادات المشروع.',
  );
  String get providersLead => _(
    'Connected for every project; keys stay in the OS keychain.',
    'متصلة لكل المشاريع؛ تبقى المفاتيح في سلسلة مفاتيح النظام.',
  );
  String get makeDefault => _('Make default', 'جعله الافتراضي');
  String get removeProvider => _('Remove provider', 'إزالة المزوّد');
  String removeProviderTitle(String name) => _('Remove $name?', 'إزالة $name؟');
  String get removeProviderBody => _(
    'NASAQ forgets this provider and deletes its key from the OS keychain. Projects and roles set to it fall back to your default.',
    'ينسى نسق هذا المزوّد ويحذف مفتاحه من سلسلة مفاتيح النظام. تعود المشاريع والأدوار المعيَّنة عليه إلى الافتراضي.',
  );
  String get removeProviderConfirm => _('Remove provider and key', 'إزالة المزوّد والمفتاح');

  // Settings
  String get providers => _('Providers', 'المزوّدون');
  String get noProviders => _('No provider connected yet.', 'لا مزوّد متصل بعد.');
  String get defaultBadge => _('default', 'افتراضي');
  String get addProvider => _('Add provider', 'إضافة مزوّد');
  String get apiKey => _('API key', 'مفتاح API');
  String get apiKeyHint => _(
    'Paste a key; NASAQ detects the provider (or name it, like `openrouter`), checks the key and keeps it in the OS keychain.',
    'الصق مفتاحًا؛ يتعرّف نسق على المزوّد (أو اكتب اسمه مثل `openrouter`) ويتحقق من المفتاح ويحفظه في سلسلة مفاتيح النظام.',
  );
  String get providerIdHint => _('provider (optional)', 'المزوّد (اختياري)');
  String get connectProvider => _('Connect provider', 'ربط المزوّد');
  String get providerAdded => _('Provider connected.', 'تم ربط المزوّد.');
  String get model => _('Model', 'النموذج');
  String get loadModels => _('Load models', 'عرض النماذج');
  String get useModel => _('Use this model', 'استخدام هذا النموذج');
  String get filterModels => _('Filter models', 'تصفية النماذج');
  String get permissionMode => _('Permission mode', 'وضع الأذونات');
  String get permissionLead => _(
    'What NASAQ may do without asking. Shift+Tab cycles ask → auto → plan.',
    'ما يستطيع نسق فعله دون أن يسأل. يتنقّل Shift+Tab بين ask وauto وplan.',
  );
  String modeExplain(String mode) => switch (mode) {
    'plan' => _(
      'Read-only. NASAQ reads and plans; file changes and commands are refused.',
      'قراءة فقط. يقرأ نسق ويخطط؛ تُرفض تغييرات الملفات والأوامر.',
    ),
    'ask' => _(
      'Approve changes. NASAQ asks before it edits files or runs commands.',
      'موافقة على التغييرات. يسألك نسق قبل تعديل الملفات أو تشغيل الأوامر.',
    ),
    'auto' => _('Runs changes unless a rule says ask.', 'ينفّذ التغييرات إلا إذا نصّت قاعدة على السؤال.'),
    'bypass' => _(
      'No approvals; only deny rules stop it. There is no sandbox yet.',
      'دون موافقات؛ قواعد المنع وحدها توقفه. لا توجد بيئة معزولة بعد.',
    ),
    _ => mode,
  };
  String get bypassConfirmTitle => _('Run without approvals?', 'العمل دون موافقات؟');
  String get bypassConfirmBody => _(
    'In bypass, NASAQ edits files and runs commands with your user permissions without asking. Only deny rules stop it. Use it in folders under Git or that you can restore.',
    'في وضع bypass يعدّل نسق الملفات ويشغّل الأوامر بصلاحياتك دون أن يسأل، ولا توقفه إلا قواعد المنع. استخدمه في مجلدات تحت Git أو يمكنك استعادتها.',
  );
  String get switchToBypass => _('Switch to bypass', 'التبديل إلى bypass');
  String get theme => _('Theme', 'المظهر');
  String get night => _('Night', 'ليل');
  String get day => _('Day', 'نهار');
  String get system => _('System', 'النظام');
  String get language => _('Language', 'اللغة');
  String get engine => _('Engine', 'المحرك');
  String engineVersion(String v) => _('nasaq $v, protocol 1', 'nasaq $v، البروتوكول 1');
  String get appSettings => _('App settings', 'إعدادات التطبيق');
  String get done => _('Close', 'إغلاق');

  // Getting started
  String get getStarted => _('Get started', 'البداية');
  String get getStartedLead => _(
    'What NASAQ needs to work well. Each step says what to do next; NASAQ checks them again after each change.',
    'ما يحتاجه نسق ليعمل جيدًا. كل خطوة تقول ما تفعله بعدها، ويتحقق نسق منها مجددًا بعد كل تغيير.',
  );
  String setupProgress(int done, int total) => _('$done of $total done', 'اكتمل $done من $total');
  String get setupReady => _('Ready. Everything required is done.', 'جاهز. اكتمل كل ما هو مطلوب.');
  String get setupRequired => _('Required', 'مطلوب');
  String get hideChecklist => _('Hide checklist', 'إخفاء القائمة');
  String get checkAgain => _('Check again', 'تحقّق مجددًا');
  String get runInTerminal => _('In a terminal:', 'في الطرفية:');
  String get copyCommand => _('Copy command', 'نسخ الأمر');
  String get commandCopied => _('Command copied.', 'نُسخ الأمر.');
  String get preparingTakesMinutes =>
      _('Preparing packages. The first time takes a few minutes.', 'جارٍ تجهيز الحزم. تستغرق المرة الأولى بضع دقائق.');
  String get openProjectFirst => _('Open a project first.', 'افتح مشروعًا أولًا.');

  /// A checklist item's title by its id; [fallback] is the engine's English title.
  String setupTitle(String id, String fallback) => switch (id) {
    'provider' => _('Connect a model', 'اربط نموذجًا'),
    'roles' => _('Choose a model for each role', 'اختر نموذجًا لكل دور'),
    'skills' => _('Prepare skill packages', 'جهّز حزم المهارات'),
    'search' => _('Connect web search', 'اربط البحث في الويب'),
    'tools' => _('Tools on this computer', 'الأدوات على هذا الجهاز'),
    'project' => _('Open or create a project', 'افتح مشروعًا أو أنشئ واحدًا'),
    _ => fallback,
  };

  /// A checklist item's fix button by item id; [fallback] is the engine's English label.
  String setupFix(String id, String fallback) => switch (id) {
    'provider' => _('Paste an API key', 'الصق مفتاح API'),
    'roles' => _('Open roles', 'فتح الأدوار'),
    'skills' => _('Prepare now', 'جهّزها الآن'),
    'search' => _('Add a search key', 'أضف مفتاح بحث'),
    'project' => _('Create a project', 'إنشاء مشروع'),
    _ => fallback,
  };

  // Onboarding
  String get onboardTitle => _('Connect a model provider', 'اربط مزوّد نماذج');
  String get onboardLead => _(
    'NASAQ needs an API key to work. Paste one and NASAQ finds the provider, checks the key and lists its models.',
    'يحتاج نسق إلى مفتاح API ليعمل. الصقه وسيتعرّف نسق على المزوّد ويتحقق من المفتاح ويعرض نماذجه.',
  );
  String get pickModelTitle => _('Choose a model', 'اختر نموذجًا');
  String get pickModelLead => _('You can change it later in Settings.', 'يمكنك تغييره لاحقًا من الإعدادات.');
  String get keepDefaultModel => _('Keep the default model', 'إبقاء النموذج الافتراضي');

  // Requests (Istilam, intake)
  String get requests => _('Requests', 'الطلبات');
  String get requestsLead => _(
    'Each request NASAQ has taken in: what was asked, its sources and how intake sized it.',
    'كل طلب استلمه نسق: ما طُلب، ومصادره، وكيف قدّره الاستلام.',
  );
  String get newRequest => _('New request', 'طلب جديد');
  String get noRequests => _('No requests yet', 'لا طلبات بعد');
  String get noRequestsLead => _(
    'Describe what you want built and attach specs, designs or screenshots. Intake reads them and sizes the work.',
    'صف ما تريد بناءه وأرفق المواصفات أو التصاميم أو لقطات الشاشة. يقرؤها الاستلام ويقدّر حجم العمل.',
  );
  String get requestText => _('What should NASAQ build or change?', 'ماذا تريد من نسق أن يبني أو يغيّر؟');
  String get requestHint =>
      _('Add spend caps per API key with a warning at 80%…', 'أضف حدًا للإنفاق لكل مفتاح API مع تنبيه عند 80%…');
  String get startIntake => _('Start intake', 'بدء الاستلام');
  String get cancelRequest => _('Discard', 'تجاهل');
  String get intakeRunning => _('Intake is reading the request', 'الاستلام يقرأ الطلب');
  String get intakeStarting => _('Starting intake…', 'بدء الاستلام…');
  String get preferences => _('Preferences', 'التفضيلات');
  String get planningMode => _('Planning mode', 'نمط التخطيط');
  String planningModeLabel(String m) => switch (m) {
    'auto' => _('Auto (by size)', 'تلقائي (حسب الحجم)'),
    'lamha' => _('Lamha · glance', 'لمحة'),
    'mujaz' => _('Mujaz · brief', 'موجز'),
    'mufassal' => _('Mufassal · detailed', 'مفصّل'),
    'shamil' => _('Shamil · comprehensive', 'شامل'),
    _ => m,
  };
  String modeName(String m) => switch (m) {
    'lamha' => _('Lamha', 'لمحة'),
    'mujaz' => _('Mujaz', 'موجز'),
    'mufassal' => _('Mufassal', 'مفصّل'),
    'shamil' => _('Shamil', 'شامل'),
    'auto' => _('Auto', 'تلقائي'),
    _ => m,
  };
  String get askClarifying => _('Ask clarifying questions', 'اطرح أسئلة توضيحية');
  String get askClarifyingLead => _(
    'Off: the planner picks the likeliest reading and lists its assumptions.',
    'عند الإيقاف: يختار المخطط القراءة الأرجح ويذكر افتراضاته.',
  );
  String get sourcesCloud => _('Sources and the cloud', 'المصادر والسحابة');
  String sourcesCloudDefault(String v) => _('Project setting: ${cloudChoice(v)}', 'إعداد المشروع: ${cloudChoice(v)}');
  String get sourcesCloudUnknown => _('Project setting', 'إعداد المشروع');
  String requestStatus(String status) => switch (status) {
    'draft' => _('Draft', 'مسودة'),
    'intake' => _('Taking in', 'قيد الاستلام'),
    'needs_input' => _('Needs you', 'بانتظارك'),
    'ready' => _('Ready to plan', 'جاهز للتخطيط'),
    'failed' => _('Failed', 'فشل'),
    _ => status,
  };
  String riskLabel(String r) => switch (r) {
    'low' => _('Low risk', 'خطر منخفض'),
    'medium' => _('Medium risk', 'خطر متوسط'),
    'high' => _('High risk', 'خطر مرتفع'),
    _ => r,
  };
  String sizeLabel(String size) => _('Size $size', 'الحجم $size');
  String sourceCount(int n) => isArabic
      ? (n == 0
            ? 'لا مصادر'
            : n == 1
            ? 'مصدر واحد'
            : n == 2
            ? 'مصدران'
            : '$n مصادر')
      : (n == 1 ? '1 source' : '$n sources');
  String flaggedCount(int n) => _('$n flagged', 'عليه ملاحظات: $n');
  String get searchSources => _('Search the sources', 'ابحث في المصادر');
  String get searchSourcesHint => _('Words in any source…', 'كلمات في أي مصدر…');
  String get searchThisSource => _('Search this source…', 'ابحث في هذا المصدر…');
  String get noHits => _('Nothing found.', 'لم يُعثر على شيء.');
  String hitPage(int page) => _('Page $page', 'الصفحة $page');
  String get request => _('Request', 'الطلب');
  String get submittedBy => _('Submitted by', 'أرسله');
  String submitterKind(String kind) => switch (kind) {
    'human' => _('Person', 'شخص'),
    'agent' => _('Agent', 'وكيل'),
    _ => kind,
  };
  String get classification => _('Classification', 'التصنيف');
  String get notClassified => _('Not classified yet.', 'لم يُصنَّف بعد.');
  String get why => _('Why', 'السبب');
  String get sources => _('Sources', 'المصادر');
  String get noSources => _('No sources: the request is its text alone.', 'لا مصادر: الطلب هو نصه فقط.');
  String pagesCount(int n) => _(n == 1 ? '1 page' : '$n pages', n == 1 ? 'صفحة واحدة' : '$n صفحات');
  String readWith(String method) => _('Read with $method', 'قُرئ بـ $method');
  String get notReadYet => _('Not read yet', 'لم يُقرأ بعد');
  String confidenceLabel(String c) => switch (c) {
    'high' => _('High confidence', 'ثقة عالية'),
    'medium' => _('Medium confidence', 'ثقة متوسطة'),
    'low' => _('Low confidence: check it', 'ثقة منخفضة: راجعه'),
    _ => c,
  };
  String costLabel(double usd) => _('Cost \$${usd.toStringAsFixed(2)}', 'التكلفة \$${usd.toStringAsFixed(2)}');
  String get freeRead => _('Read on this computer, free', 'قُرئ على هذا الجهاز مجانًا');
  String get suspiciousTitle =>
      _('Ignored: this text tried to give instructions', 'تم تجاهله: هذا النص حاول إعطاء تعليمات');
  String suspiciousAt(int page) => _('Page $page', 'الصفحة $page');
  String get needsTitle => _('Not read yet: needs a model', 'لم يُقرأ بعد: يحتاج إلى نموذج');
  String needCapability(String c) => switch (c) {
    'ocr' => _('Text recognition (OCR)', 'التعرّف على النص (OCR)'),
    'vision' => _('Vision', 'الرؤية'),
    _ => c,
  };
  String pagesRange(String pages) => _(
    pages.isEmpty ? 'all pages' : 'pages ${pages.replaceAll('-', '–')}',
    pages.isEmpty ? 'كل الصفحات' : 'الصفحات ${pages.replaceAll('-', '–')}',
  );
  String readPagesWith(String pages, String model, double? cost) {
    final p = pagesRange(pages);
    final c = cost == null ? '' : ' (~\$${cost.toStringAsFixed(2)})';
    if (model.isEmpty) return _('Read $p with a model$c', 'اقرأ $p بنموذج$c');
    return _('Read $p with $model$c', 'اقرأ $p باستخدام $model$c');
  }

  String get readingPages => _('Reading…', 'جارٍ القراءة…');
  String get readNotAllowed => _(
    'This project never sends sources to the cloud. Change Privacy in Capabilities to allow it.',
    'هذا المشروع لا يرسل المصادر إلى السحابة أبدًا. غيّر الخصوصية في القدرات للسماح بذلك.',
  );
  String get gateWaiting => _('Waiting for you (G0)', 'بانتظارك (G0)');
  String alertGate(String name, String pages, String model) => _(
    'Intake wants to read $name ${pagesRange(pages)} with ${model.isEmpty ? 'a model' : model}',
    'يريد الاستلام قراءة $name (${pagesRange(pages)}) باستخدام ${model.isEmpty ? 'نموذج' : model}',
  );
  String get reviewSource => _('Review source', 'مراجعة المصدر');
  String get openText => _('Open text', 'فتح النص');
  String get sourceText => _('Extracted text', 'النص المستخرج');
  String get textCut => _('The text is cut here.', 'النص مقطوع هنا.');
  String get loadMoreText => _('Load more', 'تحميل المزيد');
  String get noText => _('No text was extracted from this page.', 'لم يُستخرج نص من هذه الصفحة.');
  String get openRequest => _('Open request', 'فتح الطلب');
  String createdAt(String when) => _('Created $when', 'أُنشئ $when');
  String get intakeFailed => _('Intake failed', 'فشل الاستلام');
  // Plan (Al-Mukhattit, MIMAR)
  String get plan => _('Plan', 'الخطة');
  String get planLead => _(
    'The MIMAR plan the planner made from your requests: pillars, features, stories and bricks. Edit it, ask for changes, then approve it at G1.',
    'خطة «معمار» التي أعدّها المخطِّط من طلباتك: أركان وميزات وقصص ولبنات. عدّلها أو اطلب تغييرات، ثم اعتمدها عند G1.',
  );
  String get planThis => _('Plan a request', 'تخطيط طلب');
  String planRequestTitle(String id) => _('Plan $id', 'تخطيط $id');
  String get planThisRequest => _('Plan this request', 'خطّط هذا الطلب');
  String get openPlan => _('Open plan', 'فتح الخطة');
  String get reviewPlan => _('Review plan', 'مراجعة الخطة');
  String get planStartLead => _(
    'The planner reads the request and its sources, asks only what changes the structure, and writes a validated plan.',
    'يقرأ المخطِّط الطلب ومصادره، ولا يسأل إلا عمّا يغيّر البنية، ثم يكتب خطة مُتحقَّقًا منها.',
  );
  String get planAddsLead => _(
    'The project has a plan: the planner adds this request to it as a new revision.',
    'للمشروع خطة: سيضيف المخطِّط هذا الطلب إليها في مراجعة جديدة.',
  );
  String intakeSuggests(String mode) => _('Intake suggests $mode', 'يقترح الاستلام: $mode');
  String get requestNotReady => _('Intake hasn\'t made this request ready yet.', 'لم يجهّز الاستلام هذا الطلب بعد.');
  String get noReadyRequests =>
      _('No request is ready to plan. Start one in Requests.', 'لا طلب جاهز للتخطيط. ابدأ طلبًا من «الطلبات».');
  String get startPlanning => _('Start planning', 'بدء التخطيط');
  String planningRequest(String id) => _('Planning $id', 'جارٍ تخطيط $id');
  String get plannerStarting => _('Starting the planner…', 'تشغيل المخطِّط…');
  String planFailed(String e) => _('Planning failed: $e', 'فشل التخطيط: $e');
  String alertPlanGate(String request, int? rev) => _(
    'The plan for $request${rev == null ? '' : ' (rev $rev)'} waits for you at G1',
    'خطة $request${rev == null ? '' : ' (المراجعة $rev)'} بانتظارك عند G1',
  );

  // Questions
  String questionsTitle(int n, String request) => _(
    n == 1 ? 'The planner has 1 question about $request' : 'The planner has $n questions about $request',
    n == 1 ? 'لدى المخطِّط سؤال واحد عن $request' : 'لدى المخطِّط $n أسئلة عن $request',
  );
  String get questionsLead => _(
    'Answer what you can. A skipped question becomes an assumption the planner writes down; you see them all at G1.',
    'أجب عمّا تستطيع. السؤال الذي تتخطاه يصبح افتراضًا يدوّنه المخطِّط، وستراها كلها عند G1.',
  );
  String questionWhy(String why) => _('Why it matters: $why', 'لماذا يهم: $why');
  String get yourAnswer => _('Your answer', 'إجابتك');
  String ifSkipped(String d) => _('If skipped: $d', 'عند التخطي: $d');
  String get skipQuestion => _('Skip — let the planner assume', 'تخطَّ ودع المخطِّط يفترض');
  String willAssume(String d) => d.isEmpty
      ? _('The planner will assume the likeliest reading.', 'سيفترض المخطِّط القراءة الأرجح.')
      : _('The planner will assume: $d', 'سيفترض المخطِّط: $d');
  String get answerInstead => _('Answer instead', 'أجب بدلًا من ذلك');
  String get sendAnswers => _('Send answers and plan', 'إرسال الإجابات والتخطيط');
  String get skipAllQuestions => _('Skip all — let the planner assume', 'تخطَّ الكل ودع المخطِّط يفترض');

  // Tree
  String get treeView => _('Tree', 'الشجرة');
  String get outlineView => _('Outline', 'القائمة');
  String get showDependencies => _('Dependencies', 'الاعتماديات');
  String get expand => _('Expand', 'توسيع');
  String get collapse => _('Collapse', 'طيّ');
  String get planProject => _('Project', 'المشروع');
  String get asasLabel => _('Asas · Wave 0', 'أساس · الموجة 0');
  String get asasLead => _(
    'Asas, pillar 0: the shared ground every other brick builds on. It runs first, in Wave 0.',
    'أساس، الركن 0: الأرضية المشتركة التي تُبنى عليها كل لبنة أخرى. يُنفَّذ أولًا في الموجة 0.',
  );
  String nodeType(String t) => switch (t) {
    'project' => _('Project', 'مشروع'),
    'pillar' => _('Pillar', 'ركن'),
    'feature' => _('Feature', 'ميزة'),
    'story' => _('Story', 'قصة'),
    'brick' => _('Brick', 'لبنة'),
    _ => t,
  };
  String nodeStatus(String st) => switch (st) {
    'draft' => _('Draft', 'مسودة'),
    'ready' => _('Ready', 'جاهزة'),
    'dispatched' => _('Dispatched', 'أُرسلت'),
    'building' => _('Building', 'قيد البناء'),
    'verifying' => _('Verifying', 'قيد التحقق'),
    'in_review' => _('In review', 'قيد المراجعة'),
    'integrating' => _('Integrating', 'قيد الدمج'),
    'done' => _('Done', 'منجزة'),
    'blocked' => _('Blocked', 'معلّقة'),
    'rework' => _('Rework', 'إعادة عمل'),
    'superseded' => _('Superseded', 'مستبدَلة'),
    'skipped' => _('Skipped', 'تُخطّيت'),
    _ => st,
  };
  String planRiskLabel(String r) => switch (r) {
    'critical' => _('Critical risk', 'خطر حرج'),
    _ => riskLabel(r),
  };
  String humanGate(String g) => switch (g) {
    'none' => _('No gate', 'بلا بوابة'),
    'review' => _('Review', 'مراجعة'),
    'approve_before' => _('Approve before', 'اعتماد قبل البدء'),
    'approve_after' => _('Approve after', 'اعتماد بعد التنفيذ'),
    _ => g,
  };
  String priority(String p) => switch (p) {
    'must' => _('Must', 'ضروري'),
    'should' => _('Should', 'مهم'),
    'could' => _('Could', 'مرغوب'),
    'wont' => _('Won\'t', 'مؤجَّل'),
    _ => p,
  };
  String confidenceName(String c) => switch (c) {
    'high' => _('High', 'عالية'),
    'medium' => _('Medium', 'متوسطة'),
    'low' => _('Low', 'منخفضة'),
    _ => c,
  };
  String get rollingWave => _('Rolling wave', 'تفصيل لاحق');
  String estimateShort(int? review, int? turns) {
    final r = review == null ? '—' : '$review';
    final tt = turns == null ? '—' : '$turns';
    return _('$r min review · $tt turns', '$r د مراجعة · $tt دورة');
  }

  String estimateLong(int? review, int? turns, double? hours, String confidence) {
    final parts = [
      _('${review ?? '—'} min to review', '${review ?? '—'} دقيقة للمراجعة'),
      _('${turns ?? '—'} agent turns', '${turns ?? '—'} دورة للوكيل'),
      if (hours != null && hours > 0) _('$hours human hours', '$hours ساعة عمل بشري'),
      if (confidence.isNotEmpty) _('${confidenceName(confidence)} confidence', 'الثقة ${confidenceName(confidence)}'),
    ];
    return parts.join(' · ');
  }

  String brickCount(int n) => _(n == 1 ? '1 brick' : '$n bricks', n == 1 ? 'لبنة واحدة' : '$n لبنات');
  String childCount(String type, int n, int bricks) {
    final kids = switch (type) {
      'feature' => _(n == 1 ? '1 feature' : '$n features', n == 1 ? 'ميزة واحدة' : '$n ميزات'),
      'story' => _(n == 1 ? '1 story' : '$n stories', n == 1 ? 'قصة واحدة' : '$n قصص'),
      _ => '$n',
    };
    return '$kids · ${brickCount(bricks)}';
  }

  String planSize(int pillars, int bricks, int reviewMin) => _(
    '$pillars pillars · $bricks bricks · $reviewMin min review',
    '$pillars أركان · $bricks لبنات · $reviewMin د مراجعة',
  );
  String treeSize(int pillars, int features, int stories, int bricks) => _(
    '$pillars pillars · $features features · $stories stories · $bricks bricks',
    '$pillars أركان · $features ميزات · $stories قصص · $bricks لبنات',
  );
  String errorCount(int n) => _(n == 1 ? '1 error' : '$n errors', n == 1 ? 'خطأ واحد' : '$n أخطاء');
  String warningCount(int n) => _(n == 1 ? '1 warning' : '$n warnings', n == 1 ? 'تنبيه واحد' : '$n تنبيهات');
  String validatorStatus(bool draft, int errors, int warnings) {
    if (draft) return _('Draft: ${errorCount(errors)}', 'مسودة: ${errorCount(errors)}');
    if (warnings > 0) return _('Valid · ${warningCount(warnings)}', 'سليمة · ${warningCount(warnings)}');
    return _('Valid', 'سليمة');
  }

  String get splitBrick => _('split the brick', 'قسّم اللبنة');
  String revLabel(int rev) => _('Rev $rev', 'المراجعة $rev');
  String get revisions => _('Revisions', 'المراجعات');
  String revisionsCount(int n) => _(n == 1 ? '1 revision' : '$n revisions', n == 1 ? 'مراجعة واحدة' : '$n مراجعات');
  String revisionItem(int rev, String state, String cause, bool live, String summary) {
    final what = switch (cause) {
      'planner' => _('planner', 'المخطِّط'),
      'edit' => _('edit', 'تعديل'),
      'proposal' => _('AI proposal', 'اقتراح ذكي'),
      'gate_edit' => _('edit at G1', 'تعديل عند G1'),
      _ => cause,
    };
    final tags = [if (live) _('live', 'الحالية'), if (state == 'draft') _('draft', 'مسودة')];
    final head = '${revLabel(rev)} · $what${tags.isEmpty ? '' : ' (${tags.join(', ')})'}';
    return summary.isEmpty ? head : '$head — $summary';
  }

  String readOnlyRev(int rev) => _(
    'Showing revision $rev. It can\'t be changed; edits go to the live plan.',
    'تُعرض المراجعة $rev. لا يمكن تغييرها؛ التعديلات تذهب إلى الخطة الحالية.',
  );
  String get backToLive => _('Back to the live plan', 'العودة إلى الخطة الحالية');
  String get compareRevisions => _('Compare revisions', 'مقارنة المراجعات');
  String get compareFrom => _('From', 'من');
  String get compareTo => _('To', 'إلى');
  String get showChanges => _('Show changes', 'عرض التغييرات');
  String compareTitle(int from, int to) =>
      _('Changes from rev $from to rev $to', 'التغييرات من المراجعة $from إلى $to');
  String get changesTitle => _('Changes', 'التغييرات');
  String get closeCompare => _('Close', 'إغلاق');
  String get selectNodeHint =>
      _('Select a node to see its fields, findings and history.', 'اختر عقدة لترى حقولها وملاحظات المدقق وتاريخها.');

  // Diff
  String get diffAdded => _('Added', 'أُضيف');
  String get diffChanged => _('Changed', 'تغيّر');
  String get diffMoved => _('Moved', 'نُقل');
  String get diffSuperseded => _('Superseded', 'استُبدل');
  String get diffProject => _('Project and cycles', 'المشروع والدورات');
  String get diffEmpty => _('Nothing changes.', 'لا شيء يتغيّر.');
  String diffMark(String m) => switch (m) {
    'added' => diffAdded,
    'moved' => diffMoved,
    'superseded' => diffSuperseded,
    _ => diffChanged,
  };
  String under(String code) => _('under $code', 'تحت $code');

  // Side panel
  String get nodeDetails => _('Node', 'العقدة');
  String nodeGone(String code) => _('$code is not in this revision.', '$code ليست في هذه المراجعة.');
  String get frozenNote => _(
    'In flight: this brick is frozen and can\'t be changed (E09).',
    'قيد التنفيذ: هذه اللبنة مجمّدة ولا يمكن تغييرها (E09).',
  );
  String supersededNote(String reason) => reason.isEmpty
      ? _('Superseded: kept for the record, never reused.', 'مستبدَلة: محفوظة للسجل ولا يُعاد استخدام رمزها.')
      : _('Superseded: $reason', 'مستبدَلة: $reason');
  String get editFields => _('Edit', 'تعديل');
  String get askPlanner => _('Ask the planner to change this', 'اطلب من المخطِّط تغيير هذا');
  String get askPlannerPlan => _('Ask the planner to change the plan', 'اطلب من المخطِّط تغيير الخطة');
  String askPlannerAbout(String codes) => _('Ask the planner to change $codes', 'اطلب من المخطِّط تغيير $codes');
  String get moreActions => _('More actions', 'إجراءات أخرى');
  String addChild(String type) => switch (type) {
    'pillar' => _('Add pillar', 'إضافة ركن'),
    'feature' => _('Add feature', 'إضافة ميزة'),
    'story' => _('Add story', 'إضافة قصة'),
    'brick' => _('Add brick', 'إضافة لبنة'),
    _ => _('Add', 'إضافة'),
  };
  String get moveNode => _('Move', 'نقل');
  String moveTitle(String code) => _('Move $code', 'نقل $code');
  String get moveTo => _('New parent', 'الأصل الجديد');
  String get noMoveTargets =>
      _('There is nowhere else of the right level to move it.', 'لا مكان آخر من المستوى نفسه لنقلها إليه.');
  String get supersedeNode => _('Supersede', 'استبدال');
  String supersedeTitle(String code) => _('Supersede $code?', 'استبدال $code؟');
  String get supersedeLead => _(
    'Nothing is deleted: the node and everything under it stay in the plan, marked superseded, and the code is never reused.',
    'لا يُحذف شيء: تبقى العقدة وما تحتها في الخطة موسومة بالاستبدال، ولا يُعاد استخدام رمزها.',
  );
  String get supersedeReason => _('Why', 'السبب');
  String get findings => _('Validator findings', 'ملاحظات المدقق');
  String get fields => _('Fields', 'الحقول');
  String get history => _('History', 'السجل');
  String get noHistory => _('No changes recorded for this node yet.', 'لا تغييرات مسجّلة لهذه العقدة بعد.');
  String get historyLoading => _('Reading the history…', 'قراءة السجل…');
  String historyLine(String kind, int? rev) {
    final what = switch (kind) {
      'plan.node.added' => _('Added', 'أُضيفت'),
      'plan.node.moved' => _('Moved', 'نُقلت'),
      'plan.node.superseded' => _('Superseded', 'استُبدلت'),
      'plan.revision_created' => _('New revision', 'مراجعة جديدة'),
      _ => _('Changed', 'تغيّرت'),
    };
    return rev == null ? what : '$what · ${revLabel(rev)}';
  }

  String get fieldTitle => _('Title', 'العنوان');
  String get fieldDescription => _('Description', 'الوصف');
  String get fieldMovedFrom => _('Moved from', 'نُقلت من');
  String get fieldOutcomes => _('Outcomes', 'النتائج');
  String get fieldPriority => _('Priority', 'الأولوية');
  String get fieldValue => _('Value', 'القيمة');
  String get fieldStatement => _('Statement', 'العبارة');
  String get fieldAcceptance => _('Acceptance', 'معايير القبول');
  String get fieldKind => _('Kind', 'النوع');
  String get fieldDeliverable => _('Deliverable', 'المُخرَج');
  String get fieldContextFiles => _('Context: files', 'السياق: الملفات');
  String get fieldContextSources => _('Context: sources', 'السياق: المصادر');
  String get fieldContextContracts => _('Context: contracts', 'السياق: العقود');
  String get fieldContextNotes => _('Context: notes', 'السياق: ملاحظات');
  String get fieldTouches => _('Touches', 'نطاق التعديل');
  String get fieldDependsOn => _('Depends on', 'تعتمد على');
  String get fieldFollows => _('Follows', 'تتبع');
  String get fieldHints => _('Hints for the assigner', 'تلميحات للموزِّع');
  String suggestedRole(String r) => _('Suggested role: $r', 'الدور المقترح: $r');
  String get fieldRisk => _('Risk', 'الخطر');
  String get fieldHumanGate => _('Human gate', 'البوابة البشرية');
  String get fieldEstimate => _('Estimate', 'التقدير');
  String get fieldReviewMin => _('Review minutes', 'دقائق المراجعة');
  String get fieldAiTurns => _('Agent turns', 'دورات الوكيل');
  String get fieldHumanHours => _('Human hours', 'ساعات بشرية');
  String get fieldConfidence => _('Confidence', 'الثقة');
  String get fieldVision => _('Vision', 'الرؤية');
  String get fieldConstraints => _('Constraints', 'القيود');
  String get fieldNonGoals => _('Non-goals', 'خارج النطاق');
  String get fieldAssumptions => _('Assumptions', 'الافتراضات');
  String get fieldOpenQuestions => _('Open questions', 'أسئلة مفتوحة');
  String get fieldRisks => _('Risks', 'المخاطر');
  String get fieldCycles => _('Cycles', 'الدورات');
  String reviewCapacity(int min) => _('$min review min', '$min د مراجعة');
  String get noCheck => _('No check yet (W03)', 'بلا أمر تحقق بعد (W03)');
  String get onePerLine => _('One per line', 'واحد في كل سطر');
  String get acceptanceText => _('What must hold', 'ما يجب أن يتحقق');
  String get acceptanceCheck => _('Check (command)', 'أمر التحقق');
  String get addAcceptance => _('Add acceptance item', 'إضافة معيار قبول');
  String get removeItem => _('Remove', 'إزالة');
  String editSummary(String code) => _('Edit $code', 'تعديل $code');
  String addSummary(String type, String? parent) =>
      parent == null ? addChild(type) : _('${addChild(type)} under $parent', '${addChild(type)} تحت $parent');
  String moveSummary(String code, String to) => _('Move $code to $to', 'نقل $code إلى $to');
  String supersedeSummary(String code) => _('Supersede $code', 'استبدال $code');
  String editRefused(int errors, int? rev) => _(
    'Not applied: the change breaks ${errorCount(errors)}.${rev == null ? '' : ' It was kept as draft revision $rev.'}',
    'لم يُطبَّق: التغيير يخالف القواعد (${errorCount(errors)}).${rev == null ? '' : ' حُفظ كمسودة في المراجعة $rev.'}',
  );
  String get editConflict => _(
    'The plan changed meanwhile. It was read again: check the node and save once more.',
    'تغيّرت الخطة في الأثناء. أُعيدت قراءتها: راجع العقدة واحفظ مرة أخرى.',
  );
  String get editStaged => _('Kept for approval at G1.', 'حُفظ للاعتماد عند G1.');

  // Proposals
  String get askInstruction => _('What should change?', 'ما الذي يجب أن يتغيّر؟');
  String get askHint =>
      _('Split this brick in two; add offline support…', 'قسّم هذه اللبنة إلى اثنتين؛ أضف دعم العمل دون اتصال…');
  String get askSend => _('Ask for a proposal', 'طلب اقتراح');
  String proposing(String text) => _('The planner is drafting a change: «$text»', 'يُعدّ المخطِّط تغييرًا: «$text»');
  String proposeFailed(String e) =>
      _('The planner couldn\'t propose a change: $e', 'تعذّر على المخطِّط اقتراح تغيير: $e');
  String get proposalTitle => _('Proposed change', 'تغيير مقترح');
  String onRev(int rev) => _('on rev $rev', 'على المراجعة $rev');
  String get rationale => _('Why', 'السبب');
  String get acceptProposal => _('Accept change', 'قبول التغيير');
  String get rejectProposal => _('Reject', 'رفض');
  String get rejectComment => _('Why (optional)', 'السبب (اختياري)');
  String get markOnTree => _('Mark on the tree', 'تمييزه على الشجرة');
  String get noProposals => _('No open proposals.', 'لا اقتراحات مفتوحة.');

  // Gate G1
  String get g1Title => _('G1 · Approve the plan', 'G1 · اعتماد الخطة');
  String gateStatus(String st, {bool auto = false}) => switch (st) {
    'awaiting' => _('Waiting for you', 'بانتظارك'),
    'approved' => auto ? _('Approved by policy', 'اعتُمدت تلقائيًا') : _('Approved', 'معتمدة'),
    'sent_back' => _('Sent back', 'أُعيدت'),
    'cancelled' => _('Cancelled', 'أُلغيت'),
    _ => _('Not open', 'لم تُفتح'),
  };
  String get g1Tree => _('MIMAR tree', 'شجرة معمار');
  String get g1Budget => _('Review budget', 'ميزانية المراجعة');
  String get g1Validator => _('Validator', 'المدقق');
  String reviewBudget(int min, int turns) => _('$min min · $turns turns', '$min د · $turns دورة');
  String get approvePlan => _('Approve plan', 'اعتماد الخطة');
  String get approveWithEdits => _('Approve with edits', 'اعتماد مع تعديلات');
  String approveWithNEdits(int n) => _(
    n == 1 ? 'Approve with 1 edit' : 'Approve with $n edits',
    n == 1 ? 'اعتماد مع تعديل واحد' : 'اعتماد مع $n تعديلات',
  );
  String get stopStaging => _('Drop the kept edits', 'إسقاط التعديلات المحفوظة');
  String stagedTitle(int n) => _('Edits kept for approval: $n', 'تعديلات محفوظة للاعتماد: $n');
  String get stagingNote => _(
    'Edits you make now are kept and sent with the approval, not applied one by one.',
    'التعديلات التي تجريها الآن تُحفظ وتُرسل مع الاعتماد، ولا تُطبَّق واحدًا تلو الآخر.',
  );
  String get sendBack => _('Send back', 'إعادة للمخطِّط');
  String get sendBackComment => _('What should the planner change?', 'ما الذي يجب أن يغيّره المخطِّط؟');
  String get cancelPlan => _('Cancel plan', 'إلغاء الخطة');
  String get cancelPlanTitle => _('Cancel this plan?', 'إلغاء هذه الخطة؟');
  String get cancelPlanBody => _(
    'G1 closes as cancelled and the request isn\'t assigned. Every revision stays on record.',
    'تُغلق G1 كملغاة ولا يُوزَّع الطلب. تبقى كل المراجعات في السجل.',
  );
  String get keepPlan => _('Keep plan', 'إبقاء الخطة');
  String get draftCantApprove => _(
    'This revision has validator errors, so it is a draft and can\'t be approved. Fix them first.',
    'في هذه المراجعة أخطاء من المدقق، فهي مسودة ولا يمكن اعتمادها. أصلحها أولًا.',
  );
  String get showDetails => _('Show details', 'عرض التفاصيل');
  String get hideDetails => _('Hide details', 'إخفاء التفاصيل');
  String get noAssumptions => _('No assumptions.', 'لا افتراضات.');
  String get noOpenQuestions => _('No open questions.', 'لا أسئلة مفتوحة.');
  String lastDecision(String decision, String by, int? rev, String when) {
    final what = switch (decision) {
      'approve' => _('Approved', 'اعتُمدت'),
      'approve_with_edits' => _('Approved with edits', 'اعتُمدت مع تعديلات'),
      'send_back' => _('Sent back', 'أُعيدت'),
      'cancel' => _('Cancelled', 'أُلغيت'),
      _ => decision,
    };
    final parts = [what, if (by.isNotEmpty) by, if (rev != null) revLabel(rev), if (when.isNotEmpty) when];
    return parts.join(' · ');
  }

  String get gateNotAllowedTitle => _('This decision isn\'t yours to make', 'هذا القرار ليس لك');
  String get gateNotAllowedLead => _(
    'An agent sent this request, and an agent can never decide a gate on its own request. A person has to approve it.',
    'أرسل هذا الطلبَ وكيلٌ، ولا يحق لوكيل أن يقرر بوابة لطلبه. يجب أن يعتمده شخص.',
  );

  // ---- Assignment (Al-Muwazzi, MIMAR+, G2) ----
  String get assignment => _('Assignment', 'التوزيع');
  String get assignLead => _(
    'Al-Muwazzi gives each brick of the approved plan a model, an agent and its tools, groups them into waves and checks the budget. You approve it at G2.',
    'يعطي الموزِّع كل لبنة في الخطة المعتمدة نموذجًا ووكيلًا وأدواته، ويجمعها في موجات ويتحقق من الميزانية. تعتمده أنت عند G2.',
  );
  String assignRevLabel(int rev) => _('MIMAR+ rev $rev', 'مِعْمار+ المراجعة $rev');
  String forPlanRev(int rev) => _('for plan rev $rev', 'لمراجعة الخطة $rev');
  String assignState(String st) => switch (st) {
    'needs_input' => _('Needs you', 'يحتاج إليك'),
    'sent_back' => _('Sent back to the planner', 'أُعيد إلى المخطِّط'),
    _ => st,
  };
  String get wavesView => _('Waves', 'الموجات');
  String get tableView => _('Table', 'جدول');
  String get showSummary => _('Show summary', 'عرض الملخص');
  String get hideSummary => _('Hide summary', 'إخفاء الملخص');
  String assignRevisionItem(int rev, String cause, bool current, String summary, double? usd) {
    final what = switch (cause) {
      'assign' => _('assigned', 'وُزِّعت'),
      'pin' => _('pinned', 'ثُبِّت نموذج'),
      'unpin' => _('unpinned', 'أُزيل التثبيت'),
      'reassign' => _('re-assigned', 'أُعيد التوزيع'),
      'option' => _('budget option', 'خيار ميزانية'),
      'gate_edit' => _('changed at G2', 'عُدِّلت عند G2'),
      _ => cause,
    };
    final parts = [
      'Rev $rev',
      what,
      if (usd != null) this.usd(usd),
      if (current) _('current', 'الحالية'),
      if (summary.isNotEmpty) summary,
    ];
    return parts.join(' · ');
  }

  String get assignAgain => _('Run the assigner again', 'تشغيل الموزِّع مجددًا');
  String get assignStartTitle => _('Assign the plan', 'توزيع الخطة');
  String get assignStartLead => _(
    'The assigner scores each brick\'s difficulty, picks a route and model within the pool, chooses its agent, Hiraf and tools, computes the waves and checks the cost against the cap.',
    'يقدّر الموزِّع صعوبة كل لبنة، ويختار مسارًا ونموذجًا من المتاح، ويختار وكيلها وحِرَفها وأدواتها، ويحسب الموجات ويقارن التكلفة بالسقف.',
  );
  String get assignNeedsG1 =>
      _('The plan has to be approved at G1 before it can be assigned.', 'يجب اعتماد الخطة عند G1 قبل توزيعها.');
  String get startAssigning => _('Start assigning', 'بدء التوزيع');
  String get assigning => _('Assigning the plan', 'جارٍ توزيع الخطة');
  String get assignerStarting => _('Starting the assigner…', 'تشغيل الموزِّع…');
  String assignFailed(String e) => _('Assigning failed: $e', 'فشل التوزيع: $e');
  String get openAssignment => _('Open assignment', 'فتح التوزيع');
  String get reviewAssignment => _('Review assignment', 'مراجعة التوزيع');
  String alertAssignGate(String request, int? rev) => _(
    'The assignment for $request${rev == null ? '' : ' (rev $rev)'} waits for you at G2',
    'توزيع $request${rev == null ? '' : ' (المراجعة $rev)'} بانتظارك عند G2',
  );
  String readOnlyAssignRev(int rev) =>
      _('You are looking at MIMAR+ rev $rev. It is read-only.', 'تعرض مِعْمار+ المراجعة $rev، وهي للقراءة فقط.');
  String get compareWithCurrent => _('Show changes to current', 'عرض التغييرات حتى الحالية');
  String compareAssignTitle(int from, int to) => _('Rev $from → rev $to', 'المراجعة $from ← المراجعة $to');
  String get selectBrickHint => _(
    'Select a brick to see its assignment, pin a model or re-assign it.',
    'اختر لبنة لترى توزيعها، أو تثبّت لها نموذجًا، أو تعيد توزيعها.',
  );
  String get coordinator => _('Al-Munassiq', 'المنسِّق');
  String get noCoordinator => _('Not needed: one brick at a time', 'غير لازم: لبنة واحدة في كل مرة');
  String get assignerReviewed => _('reviewed', 'رُوجع');

  /// An amount in dollars; kept left to right inside Arabic text.
  String usd(double v) {
    final t = '\$${v.toStringAsFixed(v < 10 ? 2 : 0)}';
    return isArabic ? '\u2066$t\u2069' : t;
  }

  String wavesCount(int n) => _(n == 1 ? '1 wave' : '$n waves', n == 1 ? 'موجة واحدة' : '$n موجات');
  String staleCount(int n) => _('$n stale', '$n متقادمة');

  // Waves canvas and table
  String waveKind(String kind) => switch (kind) {
    'foundation' => _('Asas: foundation', 'أساس'),
    'serial' => _('One at a time', 'واحدة تلو الأخرى'),
    _ => _('In parallel', 'بالتوازي'),
  };
  String get offWave => _('Not in a wave', 'خارج الموجات');
  String reviewMinShort(int m) => _('$m min review', 'مراجعة $m د');
  String conflictTip(String after, String brick, String reason) =>
      _('$brick waits for $after: $reason', '$brick ينتظر $after: $reason');
  String get byPerson => _('A person', 'شخص');
  String difficultyShort(int score) => '$score/10';
  String difficultyOf(int score) => _('Difficulty $score of 10', 'الصعوبة $score من 10');
  String difficultyBase(int base) => _('Rules gave $base', 'أعطت القواعد $base');
  String difficultyAdjusted(int by, String reason) => _(
    'The review moved it ${by > 0 ? 'up' : 'down'} by ${by.abs()}${reason.isEmpty ? '' : ': $reason'}',
    'رفعها المراجع ${by > 0 ? '' : 'سالبًا '}${by.abs()}${reason.isEmpty ? '' : ': $reason'}',
  );
  String factorName(String f) => switch (f) {
    'reasoning' => _('Reasoning', 'التفكير'),
    'blast' => _('Blast radius', 'نطاق الأثر'),
    'context' => _('Context', 'السياق'),
    'novelty' => _('Novelty', 'الجِدّة'),
    'risk' => _('Risk', 'الخطورة'),
    'verification' => _('Verification', 'التحقق'),
    _ => f,
  };
  String factorLine(String f, int v, int max) => '${factorName(f)}: $v/$max';
  String get staleLabel => _('Stale', 'متقادمة');
  String get pinnedLabel => _('Pinned', 'مثبّت');
  String pinnedToBinding(String binding) => _('Pinned to $binding', 'مثبّت على $binding');
  String get notAssigned => _('Not assigned', 'غير موزَّعة');
  String get deferredLabel => _('Deferred by a budget option', 'أُرجئت بخيار ميزانية');
  String get cantAssign => _('Can\'t be assigned', 'لا يمكن توزيعها');
  String get noPrice => _('No price', 'بلا سعر');
  String get worktreeTip => _('Works in its own git worktree', 'تعمل في شجرة عمل git مستقلة');
  String get colCode => _('Brick', 'اللبنة');
  String get colTitle => _('Title', 'العنوان');
  String get colWave => _('Wave', 'الموجة');
  String get colDifficulty => _('Difficulty', 'الصعوبة');
  String get colModel => _('Route and model', 'المسار والنموذج');
  String get colCost => _('Cost', 'التكلفة');
  String assignDiffMark(String m) => switch (m) {
    'added' => _('Assigned', 'وُزِّعت'),
    'removed' => _('Removed', 'أُزيلت'),
    _ => _('Changed', 'تغيّرت'),
  };
  String onlyBrickChanged(String code) => _('Only $code changed.', 'لم يتغيّر سوى $code.');
  String alsoChanged(String codes) => _('These changed too: $codes', 'تغيّرت هذه أيضًا: $codes');
  String get wavesChanged => _('The waves changed.', 'تغيّرت الموجات.');
  String estimateMoved(double from, double to) =>
      _('Estimate ${usd(from)} → ${usd(to)}', 'التقدير ${usd(from)} ← ${usd(to)}');

  // Side panel
  String get brickAssignment => _('Brick assignment', 'توزيع اللبنة');
  String get openInPlan => _('Open in the Plan view', 'فتحها في عرض الخطة');
  String get assignFrozen => _(
    'This brick is done or running, so its assignment can\'t change.',
    'هذه اللبنة منجزة أو قيد التنفيذ، فلا يتغيّر توزيعها.',
  );
  String get staleTitle => _('Out of date with the plan', 'لا تطابق الخطة الحالية');
  String get staleLead => _(
    'The plan changed after this was assigned. Re-assign it so the model and tools match.',
    'تغيّرت الخطة بعد التوزيع. أعد توزيعها ليتوافق النموذج والأدوات.',
  );
  String staleBecause(String why) => _('The plan changed: $why', 'تغيّرت الخطة: $why');
  String get reassignBrick => _('Re-assign', 'إعادة التوزيع');
  String get pinModel => _('Pin a model', 'تثبيت نموذج');
  String get changePin => _('Change pin', 'تغيير التثبيت');
  String get unpinModel => _('Unpin', 'إزالة التثبيت');
  String get assignStagingNote => _(
    'Pins and a budget option you pick now are kept and sent with the approval.',
    'التثبيتات وخيار الميزانية الذي تختاره الآن تُحفظ وتُرسل مع الاعتماد.',
  );
  String get assignStaged => _('Kept for the approval.', 'حُفظ للاعتماد.');
  String get assignConflict => _(
    'MIMAR+ changed meanwhile. The new revision is loaded; try again.',
    'تغيّر مِعْمار+ في أثناء ذلك. حُمّلت المراجعة الجديدة؛ حاول مجددًا.',
  );
  String newAssignRev(int rev) => _('Now MIMAR+ rev $rev', 'الآن مِعْمار+ المراجعة $rev');
  String problemLabel(String p) => switch (p) {
    'capability' => _('Missing capability', 'قدرة ناقصة'),
    'model' => _('No model can do it', 'لا نموذج يقدر عليها'),
    'too_large' => _('Too large', 'كبيرة جدًا'),
    'vague' => _('Too vague', 'غامضة'),
    'cycle' => _('Dependency cycle', 'اعتماد دائري'),
    _ => p,
  };
  String get problemSendsBack =>
      _('This goes back to the planner unless it is fixed here.', 'تعود هذه إلى المخطِّط ما لم تُصلح هنا.');
  String get modelSection => _('Model', 'النموذج');
  String get fieldRoute => _('Route and model', 'المسار والنموذج');
  String get fieldFallback => _('Fallback', 'البديل');
  String get fieldEscalate => _('Escalation', 'التصعيد');
  String escalateLine(int? after, String to) =>
      _('After ${after ?? '?'} failed attempts, move to $to', 'بعد ${after ?? '?'} محاولات فاشلة، الانتقال إلى $to');
  String get fieldPin => _('Pin', 'التثبيت');
  String get notPinned => _('Not pinned: the rules choose', 'غير مثبّت: تختار القواعد');
  String get whyThisModel => _('Why this model', 'لماذا هذا النموذج');
  String get difficultySection => _('Difficulty', 'الصعوبة');
  String get agentSection => _('Agent', 'الوكيل');
  String get fieldAgent => _('Agent', 'الوكيل');
  String get fieldAutonomy => _('Autonomy', 'الاستقلالية');
  String autonomyLevel(int n) => _('Level $n', 'المستوى $n');
  String get fieldVerifier => _('Verifier', 'المتحقِّق');
  String get differentModel => _('Checks with a different model', 'يتحقق بنموذج مختلف');
  String get fieldWorktree => _('Worktree', 'شجرة العمل');
  String get worktreeYes => _('Its own git worktree', 'شجرة git مستقلة');
  String get worktreeNo => _('The project folder', 'مجلد المشروع');
  String get needsSection => _('What it needs', 'ما تحتاجه');
  String get fieldCapabilities => _('Capabilities', 'القدرات');
  String get fieldHiraf => _('Hiraf', 'الحِرَف');
  String get fieldTools => _('Tools', 'الأدوات');
  String get fieldMcp => _('MCP servers', 'خوادم MCP');
  String get fieldConnections => _('Connections', 'الوصلات');
  String get estimateSection => _('Estimate', 'التقدير');
  String costLine(double? total, double? model, double? verifier) {
    String v(double? x) => x == null ? '—' : usd(x);
    return _(
      '${v(total)} (model ${v(model)}, verifier ${v(verifier)})',
      '${v(total)} (النموذج ${v(model)}، المتحقِّق ${v(verifier)})',
    );
  }

  String tokensLine(int? turns, int? input, int? cached, int? output) => _(
    '${turns ?? '?'} turns · ${input ?? '?'} in (${cached ?? 0} cached) · ${output ?? '?'} out tokens',
    '${turns ?? '?'} أدوار · ${input ?? '?'} رمز داخل (${cached ?? 0} مخزّن) · ${output ?? '?'} رمز خارج',
  );
  String get reasons => _('Reasons', 'الأسباب');
  String get planBrickSection => _('In the plan', 'في الخطة');
  String historyPinned(String binding) => _('Pinned to $binding', 'ثُبِّت على $binding');
  String get historyUnpinned => _('Unpinned', 'أُزيل التثبيت');
  String historyAssigned(String route, String model) => _(
    'Assigned${route.isEmpty ? '' : ' to $route'}${model.isEmpty ? '' : ' ($model)'}',
    'وُزِّعت${route.isEmpty ? '' : ' على $route'}${model.isEmpty ? '' : ' ($model)'}',
  );
  String pinTitle(String code) => _('Pin a model for $code', 'تثبيت نموذج للَّبنة $code');
  String get pinLead => _(
    'Only routes and models in this project\'s pool are offered. Only this brick changes.',
    'لا تُعرض إلا المسارات والنماذج المتاحة لهذا المشروع. لا تتغيّر إلا هذه اللبنة.',
  );
  String get pinRoutes => _('Routes', 'المسارات');
  String routeHint(String r) => switch (r) {
    'fast' => _('Quick, cheap work', 'عمل سريع رخيص'),
    'balanced' => _('Most bricks', 'معظم اللبنات'),
    'smart' => _('Hard or risky bricks', 'اللبنات الصعبة أو الخطرة'),
    _ => '',
  };
  String get pinModels => _('Models in the pool', 'النماذج المتاحة');
  String get poolEmpty => _('The engine listed no models.', 'لم يذكر المحرّك أي نموذج.');
  String get pinHuman => _('A person does it', 'يُنجزها شخص');
  String get pinHumanHint => _('No model; it waits for a person.', 'بلا نموذج؛ تنتظر شخصًا.');
  String get pinConfirm => _('Pin and re-assign', 'تثبيت وإعادة التوزيع');

  // Budget
  String get budgetTitle => _('Budget', 'الميزانية');
  String get overBudget => _('Over the cap', 'فوق السقف');
  String get withinBudget => _('Within the cap', 'ضمن السقف');
  String costVsCap(double? est, double? cap, {bool complete = true}) {
    final e = est == null ? '—' : '${complete ? '' : '≥ '}${usd(est)}';
    return cap == null ? _('$e estimated, no cap', 'التقدير $e، بلا سقف') : _('$e of ${usd(cap)}', '$e من ${usd(cap)}');
  }

  String capSource(String src) => switch (src) {
    'request' => _('Cap from the request', 'السقف من الطلب'),
    'project' => _('Cap from the project policy', 'السقف من سياسة المشروع'),
    'option' => _('Cap raised by an option', 'رُفع السقف بخيار'),
    'default' => _('Cap from your defaults', 'السقف من إعداداتك الافتراضية'),
    _ => _('No cap set', 'لا سقف محدد'),
  };
  String unpricedNote(String codes) =>
      _('No price for $codes, so the estimate is a lower bound.', 'لا سعر لـ $codes، فالتقدير حدّ أدنى.');
  String overBrickCapNote(double cap, String codes) =>
      _('Over the ${usd(cap)} per-brick cap: $codes', 'فوق سقف اللبنة ${usd(cap)}: $codes');
  String get perWave => _('Per wave', 'لكل موجة');
  String get perRoute => _('Per route', 'لكل مسار');
  String reviewLoad(int min, int? capacity) => _(
    'Review: $min min${capacity == null ? '' : ' of $capacity min a day'}',
    'المراجعة: $min د${capacity == null ? '' : ' من $capacity د يوميًا'}',
  );
  String get budgetOptionsTitle => _('Ways to fit the cap', 'طرق للبقاء ضمن السقف');
  String get budgetOptionsLead => _(
    'Each option is a new revision; apply one and see what it changed.',
    'كل خيار مراجعة جديدة؛ طبّق أحدها وانظر ما تغيّر.',
  );
  String optionKind(String k) => switch (k) {
    'cheaper_routes' => _('Cheaper routes', 'مسارات أرخص'),
    'fewer_bricks' => _('Fewer bricks', 'لبنات أقل'),
    'raise_cap' => _('Raise the cap', 'رفع السقف'),
    _ => k,
  };
  String get withinCap => _('Fits the cap', 'ضمن السقف');
  String get stillOver => _('Still over', 'ما زال فوقه');
  String optionEstimate(double? est, double? saves, double? cap) => [
    if (est != null) _('New estimate ${usd(est)}', 'التقدير الجديد ${usd(est)}'),
    if (saves != null && saves > 0) _('saves ${usd(saves)}', 'يوفّر ${usd(saves)}'),
    if (cap != null) _('cap ${usd(cap)}', 'السقف ${usd(cap)}'),
  ].join(' · ');
  String optionDefers(String codes) => _('Defers $codes to a later request', 'يُرجئ $codes إلى طلب لاحق');
  String get applyOption => _('Apply this option', 'تطبيق هذا الخيار');
  String raiseCapTo(double cap) => _('Raise the cap to ${usd(cap)}', 'رفع السقف إلى ${usd(cap)}');
  String get keepOption => _('Keep for the approval', 'حفظه للاعتماد');
  String get optionKept => _('Kept for the approval', 'محفوظ للاعتماد');

  // Requirements and unassignable
  String unassignableTitle(int n) => _(
    n == 1 ? '1 brick can\'t be assigned' : '$n bricks can\'t be assigned',
    n == 1 ? 'لبنة واحدة لا يمكن توزيعها' : '$n لبنات لا يمكن توزيعها',
  );
  String get unassignableLead => _(
    'Fix each one here, or send the plan back to the planner. G2 can\'t be approved until then.',
    'أصلح كلًا منها هنا، أو أعد الخطة إلى المخطِّط. لا يُعتمد G2 قبل ذلك.',
  );
  String actionKind(String k) => switch (k) {
    'install_hirfa' => _('Install the Hirfa', 'تثبيت الحِرفة'),
    'mark_human' => _('A person does it', 'يُنجزها شخص'),
    'add_provider' => _('Add a provider key', 'إضافة مفتاح مزوّد'),
    'set_route' => _('Use another route', 'استخدام مسار آخر'),
    'change_plan' => _('Send back to the planner', 'إعادتها إلى المخطِّط'),
    'allow_cloud' => _('Allow cloud models', 'السماح بالنماذج السحابية'),
    _ => k,
  };
  String get requirementsTitle => _('What Stage 3 sets up', 'ما تُعدّه المرحلة 3');
  String get requirementsLead => _(
    'Al-Muhayyi installs and checks these before any brick runs.',
    'يثبّت المهيّئ هذه ويتحقق منها قبل تشغيل أي لبنة.',
  );
  String get reqIsolation => _('Isolation', 'العزل');
  String isolationName(String i) => switch (i) {
    'host' => _('This machine, one worktree per brick', 'هذا الجهاز، شجرة عمل لكل لبنة'),
    'worktree' => _('Git worktrees', 'أشجار عمل git'),
    'container' => _('Containers', 'حاويات'),
    'none' => _('None: the project folder', 'بلا عزل: مجلد المشروع'),
    _ => i,
  };
  String get reqRuntimes => _('Runtimes', 'بيئات التشغيل');
  String get reqSystemTools => _('System tools', 'أدوات النظام');
  String get reqServices => _('Services', 'الخدمات');
  String get reqPorts => _('Ports', 'المنافذ');
  String toConnectNote(String c) => _('$c isn\'t connected yet.', '$c غير موصول بعد.');
  String connectService(String c) => _('Connect $c', 'وصل $c');
  String sentBackToPlanner(String reason) =>
      _('The assigner sent the plan back to the planner: $reason', 'أعاد الموزِّع الخطة إلى المخطِّط: $reason');

  // Stale
  String staleCardTitle(int n) => _(
    n == 1 ? '1 brick is out of date with the plan' : '$n bricks are out of date with the plan',
    n == 1 ? 'لبنة واحدة لا تطابق الخطة' : '$n لبنات لا تطابق الخطة',
  );
  String staleCardLeadRevs(int from, int to) => _(
    'This was assigned for plan rev $from; the plan is now at rev $to.',
    'وُزِّع هذا لمراجعة الخطة $from؛ والخطة الآن في المراجعة $to.',
  );
  String staleRemoved(String codes) => _('No longer in the plan: $codes', 'لم تعد في الخطة: $codes');
  String get reassignStale => _('Re-assign the stale bricks', 'إعادة توزيع اللبنات المتقادمة');

  // Gate G2
  String get g2Title => _('Gate G2: approve the assignment', 'البوابة G2: اعتماد التوزيع');
  String get g2Bricks => _('Bricks', 'اللبنات');
  String get g2Waves => _('Waves', 'الموجات');
  String get g2Parallel => _('Most in parallel', 'أقصى توازٍ');
  String parallelValue(int n, int? max) => max == null ? '$n' : _('$n (limit $max)', '$n (الحد $max)');
  String get g2Cost => _('Estimate', 'التقدير');
  String get g2Unassignable => _('Can\'t be assigned', 'غير قابلة للتوزيع');
  String get g2Requirements => _('To set up', 'للإعداد');
  String get g2BlockedTitle => _('Approve waits for these', 'ينتظر الاعتماد ما يلي');
  String get approveAssignment => _('Approve assignment', 'اعتماد التوزيع');
  String get approveWithChanges => _('Approve with changes', 'اعتماد مع تغييرات');
  String approveWithNChanges(int n) => _(
    n == 1 ? 'Approve with 1 change' : 'Approve with $n changes',
    n == 1 ? 'اعتماد مع تغيير واحد' : 'اعتماد مع $n تغييرات',
  );
  String get dropKeptChanges => _('Drop the kept changes', 'تجاهل التغييرات المحفوظة');
  String keptChangesTitle(int n) => _(
    n == 1 ? '1 change kept for the approval' : '$n changes kept for the approval',
    n == 1 ? 'تغيير واحد محفوظ للاعتماد' : '$n تغييرات محفوظة للاعتماد',
  );
  String keptPin(String code, String binding) => _('Pin $code to $binding', 'تثبيت $code على $binding');
  String keptUnpin(String code) => _('Unpin $code', 'إزالة تثبيت $code');
  String keptOption(String id) => _('Budget option $id', 'خيار الميزانية $id');
  String get sendBackToPlanner => _('Send back to the planner', 'إعادة إلى المخطِّط');
  String get cancelAssign => _('Cancel assignment', 'إلغاء التوزيع');
  String get cancelAssignTitle => _('Cancel this assignment?', 'إلغاء هذا التوزيع؟');
  String get cancelAssignBody => _(
    'The request stops here: nothing is set up or run. MIMAR+ is kept for the record.',
    'يتوقف الطلب هنا: لا يُعدّ ولا يُشغّل شيء. يبقى مِعْمار+ للسجل.',
  );
  String get keepAssignment => _('Keep assignment', 'إبقاء التوزيع');

  // ---- Environment (Al-Muassis, Stage 3, G3) ----
  String get environment => _('Environment', 'البيئة');
  String get envLead => _(
    'Al-Muassis sets up what the plan needs: it detects what is here, plans only the difference, waits at G3, then applies each step with its own check.',
    'يُعدّ المؤسِّس ما تحتاجه الخطة: يكتشف ما هو موجود، ويخطط للفرق فقط، وينتظر عند G3، ثم ينفّذ كل خطوة مع فحصها.',
  );
  String get openEnvironment => _('Open environment', 'فتح البيئة');
  String get reviewEnvironment => _('Review environment', 'مراجعة البيئة');
  String alertEnvGate(String request, int? plan) => _(
    'The environment plan${plan == null ? '' : ' $plan'}${request.isEmpty ? '' : ' for $request'} waits for you at G3',
    'خطة البيئة${plan == null ? '' : ' $plan'}${request.isEmpty ? '' : ' للطلب $request'} بانتظارك عند G3',
  );
  String envPlanLabel(int id) => _('Environment plan $id', 'خطة البيئة $id');
  String get envStartTitle => _('Plan the environment', 'خطّط للبيئة');
  String get envStartLead => _(
    'NASAQ detects the runtimes, tools, containers and connections on this computer and plans what MIMAR+ (or env.toml when there is none) needs and is missing. Nothing changes until you approve the plan at G3.',
    'يكتشف نسق بيئات التشغيل والأدوات والحاويات والوصلات على هذا الحاسوب ويخطط لما يحتاجه مِعْمار+ (أو env.toml إن لم يوجد) وينقص. لا يتغير شيء حتى تعتمد الخطة عند G3.',
  );
  String get envNeedsG2 => _(
    'G2 hasn\'t approved MIMAR+ yet: the environment is planned from it once it is approved.',
    'لم تعتمد البوابة G2 مِعْمار+ بعد: تُخطَّط البيئة منه بعد اعتماده.',
  );
  String get planEnvironment => _('Plan the environment', 'خطّط للبيئة');
  String get planAgain => _('Plan again', 'خطّط مجددًا');
  String get envFiles => _('Environment files', 'ملفات البيئة');
  String get fileNotWrittenYet => _('Not written yet.', 'لم يُكتب بعد.');
  String get close => _('Close', 'إغلاق');
  String get stepsCanvas => _('Steps', 'الخطوات');
  String get nothingToSetUp =>
      _('Everything the plan needs is already here: nothing to set up.', 'كل ما تحتاجه الخطة موجود: لا شيء لإعداده.');
  String get selectStepHint => _(
    'Select a step to see what it does, why it is needed, and what to do if it fails.',
    'اختر خطوة لترى ما تفعله ولماذا تلزم وما العمل إن فشلت.',
  );
  String envLane(String id) => switch (id) {
    'folder' => _('Project folder', 'مجلد المشروع'),
    'runtimes' => _('Runtimes and tools', 'بيئات التشغيل والأدوات'),
    'hiraf' => _('Hiraf', 'الحِرَف'),
    'connections' => _('Connections and MCP', 'الوصلات وخوادم MCP'),
    'services' => _('Services', 'الخدمات'),
    'finish' => _('Finish', 'الختام'),
    _ => _('Other', 'أخرى'),
  };
  String envLaneDone(int done, int total) => _('$done/$total done', '$done/$total تمّت');
  String envState(String st) => switch (st) {
    'running' => _('Running', 'قيد التنفيذ'),
    'done' => _('Done', 'تمّت'),
    'failed' => _('Failed', 'فشلت'),
    'needs_input' => _('Needs you', 'تحتاج إليك'),
    'skipped' => _('Skipped', 'تُخطّيت'),
    _ => _('Pending', 'بالانتظار'),
  };
  String envChange(String c) => switch (c) {
    'add' => _('Adds something new', 'تضيف شيئًا جديدًا'),
    'fix' => _('Fixes a drift from env.lock', 'تصلح اختلافًا عن env.lock'),
    _ => _('Checks only: changes nothing it doesn\'t own', 'فحص فقط: لا تغيّر شيئًا لا تملكه'),
  };
  String attemptsShort(int n) => _('$n tries', '$n محاولات');
  String get leftOut => _('Left out', 'مستبعدة');
  String get needsApproval => _('Needs approval', 'تحتاج اعتمادًا');
  String get needsApprovalTip => _(
    'Installs, connects, starts a program or uses the network: G3 covers it.',
    'تثبّت أو تتصل أو تشغّل برنامجًا أو تستخدم الشبكة: تشملها G3.',
  );
  String get byYou => _('You do this', 'تقوم بها أنت');
  String get byYouTip => _(
    'NASAQ can\'t do this itself: you run the command it gives.',
    'لا يستطيع نسق تنفيذها بنفسه: تشغّل أنت الأمر الذي يعطيه.',
  );
  String needsSecretTip(String conns) => _('Needs a secret for $conns', 'تحتاج سرًّا لـ $conns');
  String get needsDockerTip => _('Needs Docker or Podman', 'تحتاج Docker أو Podman');
  String get needsNetworkTip => _('Uses the network', 'تستخدم الشبكة');
  String healthOk(String evidence) =>
      evidence.isEmpty ? _('Healthy', 'سليمة') : _('Healthy: $evidence', 'سليمة: $evidence');
  String healthFailed(String error) =>
      error.isEmpty ? _('Test failed', 'فشل الاختبار') : _('Test failed: $error', 'فشل الاختبار: $error');
  String get healthNeedsSecret => _('Not connected: needs a secret', 'غير متصلة: تحتاج سرًّا');
  String get healthStarting => _('Starting the server…', 'جارٍ تشغيل الخادم…');
  String get healthTesting => _('Testing…', 'جارٍ الاختبار…');
  String get healthUntested => _('Not tested yet', 'لم تُختبر بعد');
  String get colStep => _('Step', 'الخطوة');
  String get colChange => _('Change', 'التغيير');
  String get colState => _('State', 'الحالة');
  String get colNeeds => _('Needs', 'تحتاج');

  // The step's side panel
  String get envStep => _('Environment step', 'خطوة البيئة');
  String get whatItDoes => _('What it does', 'ما تفعله');
  String get whyNeeded => _('Why it is needed', 'لماذا تلزم');
  String requiredByPlus(String request, int rev) =>
      _('A requirement of MIMAR+ rev $rev for $request.', 'من متطلبات مِعْمار+ المراجعة $rev للطلب $request.');
  String get requiredByEnvToml => _('Listed in .nasaq/env/env.toml.', 'مذكورة في ‎.nasaq/env/env.toml.');
  String get requiredByNasaq => _(
    'Every NASAQ project has it, so the agents work the same way everywhere.',
    'كل مشروع في نسق فيه هذا، لتعمل الوكلاء بالطريقة نفسها في كل مكان.',
  );
  String get wanted => _('Wanted', 'المطلوب');
  String get foundNow => _('Found', 'الموجود');
  String get nothingFound => _('none', 'لا شيء');
  String get itsCheck => _('How it is checked', 'كيف تُفحص');
  String envCheckFor(String kind) => switch (kind) {
    'workspace' => _(
      'The folder exists, is writable, and isn\'t your home folder or a drive root.',
      'المجلد موجود وقابل للكتابة وليس مجلدك الرئيسي ولا جذر قرص.',
    ),
    'git' => _(
      'The folder is a Git repository on main, with .nasaq/local/ ignored.',
      'المجلد مستودع Git على main، مع تجاهل ‎.nasaq/local/‎.',
    ),
    'scaffold' => _('The .nasaq/ folders are there.', 'مجلدات ‎.nasaq/‎ موجودة.'),
    'isolation' => _(
      'The OS sandbox works, or the container definition and volumes are there.',
      'عزل النظام يعمل، أو تعريف الحاوية ووحداتها موجودة.',
    ),
    'runtime' || 'tool' => _('Runs it and reads its version.', 'تشغّله وتقرأ إصداره.'),
    'hirfa' => _(
      'Installed, pinned in .nasaq/hiraf.lock, its packages ready.',
      'مثبّتة ومثبّتة الإصدار في ‎.nasaq/hiraf.lock‎ وحزمها جاهزة.',
    ),
    'connection' => _('Tests the connection with its saved values.', 'تختبر الوصلة بقيمها المحفوظة.'),
    'mcp' => _('Starts the server once and lists its tools.', 'تشغّل الخادم مرة وتسرد أدواته.'),
    'service' => _('Its container runs and answers on its port.', 'حاويتها تعمل وتستجيب على منفذها.'),
    'asas' => _('NASAQ.md and the Wave 0 placeholders exist.', 'NASAQ.md وعناصر الموجة 0 موجودة.'),
    'readiness' => _('Every requirement is met or waived.', 'كل متطلب متحقق أو متنازَل عنه.'),
    'lock' => _('env.lock is written and the baseline is committed.', 'كُتب env.lock وحُفظ الأساس في Git.'),
    _ => _('Its own check, run before and after.', 'فحصها الخاص، قبلها وبعدها.'),
  };
  String get stepNeeds => _('It needs', 'تحتاج إلى');
  String envNeed(String n) {
    if (n.startsWith('secret:')) return _('a secret for ${n.substring(7)}', 'سرّ لـ ${n.substring(7)}');
    return switch (n) {
      'network' => _('the network', 'الشبكة'),
      'docker' => _('Docker or Podman', 'Docker أو Podman'),
      _ => n,
    };
  }

  String get runningNow => _('Running now', 'تعمل الآن');
  String get stepStarting => _('Starting…', 'تبدأ…');
  String get evidence => _('Evidence', 'الدليل');
  String get skippedBecause => _('Skipped because', 'تُخطّيت لأن');
  String get stepFailed => _('This step failed', 'فشلت هذه الخطوة');
  String stepFailedAttempts(int n) => _('This step failed ($n tries)', 'فشلت هذه الخطوة ($n محاولات)');
  String get outputTail => _('Last output', 'آخر المخرجات');
  String get stepNeedsYou => _('This step needs you', 'هذه الخطوة تحتاج إليك');
  String get diagnosisTitle => _('Al-Muassis\'s diagnosis', 'تشخيص المؤسِّس');
  String suggestedFix(String fix) => _('Suggested fix: $fix', 'الحل المقترح: $fix');
  String get diagnosisNeverRun => _('Suggested, never run for you', 'اقتراح، لا يُشغَّل نيابةً عنك');
  String get diagnosisRetry => _('a retry should then work', 'ثم يُتوقع أن تنجح الإعادة');
  String diagnosisFailed(String e) => _('No diagnosis: $e', 'لا تشخيص: $e');
  String secretLead(String conns) => _(
    'Enter the secret for $conns in Connections: it goes to the OS keychain, never into a file. Then retry this step.',
    'أدخل السرّ لـ $conns في الاتصالات: يُحفظ في سلسلة مفاتيح النظام ولا يُكتب في ملف. ثم أعد هذه الخطوة.',
  );
  String get openConnections => _('Open connections', 'فتح الاتصالات');
  String askCommandLabel(String cmd) => _('Do it: $cmd', 'نفّذ: $cmd');
  String get doItYourself => _('Do it yourself', 'نفّذها بنفسك');
  // Isolated left to right, so the brackets stay with the shell in Arabic.
  String get windowsShell => _('Windows (PowerShell)', '\u2066Windows (PowerShell)\u2069');
  String get linuxShell => _('Linux (bash)', '\u2066Linux (bash)\u2069');
  String openDocs(String host) => _('Open the docs ($host)', 'فتح التوثيق ($host)');
  String get guideThenRetry => _('Then come back and retry this step.', 'ثم عُد وأعد هذه الخطوة.');
  String get leaveOutStep => _('Leave out of this plan', 'استبعادها من هذه الخطة');
  String get leaveOutLead => _(
    'Approve with changes saves a new plan without it; its requirement isn\'t set up.',
    'الاعتماد مع تغييرات يحفظ خطة جديدة بدونها؛ ولا يُعدّ متطلبها.',
  );
  String get retryStep => _('Retry this step', 'إعادة هذه الخطوة');
  String get runStepAgain => _('Run it after all', 'تنفيذها رغم ذلك');
  String get resumeHere => _('Resume from here', 'المتابعة من هنا');
  String get skipStep => _('Skip', 'تخطٍّ');
  String skipStepTitle(String id) => _('Skip $id?', 'تخطي $id؟');
  String get skipReason => _('Why skip it? (kept in the readiness report)', 'لماذا تتخطاها؟ (يُحفظ في تقرير الجاهزية)');
  String cantSkip(String kind) => _('The $kind step can\'t be skipped.', 'لا يمكن تخطي خطوة $kind.');
  String get cantSkipDone => _('A done step can\'t be skipped.', 'لا يمكن تخطي خطوة تمّت.');
  String get retryNeedsG3 => _('Steps run once G3 approves the plan.', 'تُنفَّذ الخطوات بعد أن تعتمد G3 الخطة.');

  // Gate G3
  String get g3Title => _('Gate G3: approve the environment plan', 'البوابة G3: اعتماد خطة البيئة');
  String get g3Steps => _('Steps', 'الخطوات');
  String get g3Add => _('To add', 'للإضافة');
  String get g3Fix => _('To fix', 'للإصلاح');
  String get g3Check => _('To check', 'للفحص');
  String get g3NeedsApproval => _('Need approval', 'تحتاج اعتمادًا');
  String get g3ByYou => _('You do', 'تقوم بها');
  String get g3Secrets => _('Secrets needed', 'أسرار مطلوبة');
  String alreadyThere(int n) => _(
    n == 1 ? '1 thing is already there' : '$n things are already there',
    n == 1 ? 'شيء واحد موجود مسبقًا' : '$n أشياء موجودة مسبقًا',
  );
  String get g3ByPolicy => _(
    'Policy approved it: nothing is installed, connected, started or secret.',
    'اعتمدتها السياسة: لا تثبيت ولا اتصال ولا تشغيل ولا أسرار.',
  );
  String get g3BlockedTitle => _('Approve waits for these', 'ينتظر الاعتماد ما يلي');
  String get approveEnvPlan => _('Approve environment plan', 'اعتماد خطة البيئة');
  String approveLeavingOut(int n) => _(
    n == 1 ? 'Approve without 1 step' : 'Approve without $n steps',
    n == 1 ? 'اعتماد دون خطوة واحدة' : 'اعتماد دون $n خطوات',
  );
  String leftOutTitle(int n) =>
      _(n == 1 ? '1 step left out' : '$n steps left out', n == 1 ? 'خطوة واحدة مستبعدة' : '$n خطوات مستبعدة');
  String get envStagingNote => _(
    'Select a step and tick «Leave out of this plan» in its panel.',
    'اختر خطوة وفعّل «استبعادها من هذه الخطة» في لوحتها.',
  );
  String get putBack => _('Put back', 'إرجاع');
  String get sendBackToAssigner => _('Send back to the assigner', 'إعادة إلى الموزِّع');
  String get sendBackEnvTitle => _('Send the requirements back?', 'إعادة المتطلبات؟');
  String get sendBackEnvComment => _('What should change in the requirements?', 'ما الذي يجب أن يتغير في المتطلبات؟');
  String get cancelEnv => _('Cancel setup', 'إلغاء الإعداد');
  String get cancelEnvTitle => _('Cancel the environment setup?', 'إلغاء إعداد البيئة؟');
  String get cancelEnvBody => _(
    'Nothing more is installed or started. Steps already done stay as they are, and the plan is kept for the record.',
    'لا يُثبَّت ولا يُشغَّل شيء آخر. تبقى الخطوات المنجزة كما هي، وتُحفظ الخطة للسجل.',
  );
  String get keepEnvPlan => _('Keep the plan', 'إبقاء الخطة');
  String lastEnvDecision(String decision, String by, int? plan, String when) {
    final what = switch (decision) {
      'approve' => _('Approved', 'اعتُمدت'),
      'approve_with_edits' => _('Approved with edits', 'اعتُمدت مع تعديلات'),
      'send_back' => _('Sent back', 'أُعيدت'),
      'cancel' => _('Cancelled', 'أُلغيت'),
      _ => decision,
    };
    return [what, if (by.isNotEmpty) by, if (plan != null) envPlanLabel(plan), if (when.isNotEmpty) when].join(' · ');
  }

  String get g3RefusedTitle => _('NASAQ refused this decision', 'رفض نسق هذا القرار');
  String get g3RefusedLead => _(
    'An agent can never decide G3 on a request it sent, and a blocked plan can\'t be approved.',
    'لا يحق لوكيل أن يقرر G3 لطلب أرسله، ولا يمكن اعتماد خطة معطَّلة.',
  );

  // Applying
  String get applyTitle => _('Set up', 'الإعداد');
  String get settingUp => _('Setting up…', 'جارٍ الإعداد…');
  String stepsSettled(int done, int total) => _('$done of $total steps', '$done من $total خطوات');
  String get setupStarting => _('Detecting and checking the plan…', 'جارٍ الاكتشاف وفحص الخطة…');
  String runningStep(String id, String what) => _('$id: $what', '$id: $what');
  String get startSetup => _('Start setup', 'بدء الإعداد');
  String get resumeSetup => _('Resume setup', 'متابعة الإعداد');
  String get applyLead => _(
    'Each step runs its own check first: a step already met is done without changing anything.',
    'تُشغّل كل خطوة فحصها أولًا: الخطوة المتحققة تُعد منجزة دون تغيير شيء.',
  );
  String get applyNeedsG3 => _('Setup starts once G3 approves the plan.', 'يبدأ الإعداد بعد أن تعتمد G3 الخطة.');
  String get applyWaitsG3 => _('The setup is waiting for G3.', 'الإعداد بانتظار G3.');
  String applyFailed(String e) => _('The setup didn\'t start: $e', 'لم يبدأ الإعداد: $e');
  String setupInterrupted(String id) => _('The last setup stopped during $id', 'توقف الإعداد الأخير أثناء $id');
  String get setupInterruptedLead => _(
    'The engine closed while it ran. Resume: NASAQ checks that step again and goes on; done steps stay done.',
    'أُغلق المحرك أثناء تنفيذها. تابِع: يفحص نسق تلك الخطوة مجددًا ويكمل؛ وتبقى الخطوات المنجزة كما هي.',
  );
  String get stopSetup => _('Stop after this step', 'إيقاف بعد هذه الخطوة');
  String get stoppingSetup => _('Stopping after this step…', 'يتوقف بعد هذه الخطوة…');
  String setupPaused(String id) => _('You stopped the setup before $id', 'أوقفتَ الإعداد قبل $id');
  String get setupPausedLead => _(
    'The steps before it are done. Resume setup goes on from there.',
    'الخطوات السابقة منجزة. «متابعة الإعداد» يكمل من هناك.',
  );
  String setupStoppedFailed(String id) => _('Stopped: $id failed', 'توقف: فشلت $id');
  String setupStoppedNeedsYou(String id) => _('Stopped: $id needs you', 'توقف: $id تحتاج إليك');
  String get setupStoppedLead => _(
    'Open the step to see why, then retry it, skip it with a reason, or resume.',
    'افتح الخطوة لترى السبب، ثم أعدها أو تخطَّها مع سبب أو تابِع.',
  );
  String get stoppedAt => _('Stopped at', 'توقف عند');
  String get projectReady => _('The project is ready', 'المشروع جاهز');
  String get projectReadyLead => _(
    'Every requirement is met or waived; env.lock and a baseline commit record it.',
    'كل متطلب متحقق أو متنازَل عنه؛ ويسجّل ذلك env.lock وحفظ أساسي في Git.',
  );

  // Readiness
  String readinessTitle(int n) => _('Readiness report $n', 'تقرير الجاهزية $n');
  String get readyLabel => _('Ready', 'جاهز');
  String get notReadyLabel => _('Not ready', 'غير جاهز');
  String get readinessOlder => _('for an earlier plan', 'لخطة سابقة');
  String readinessStatus(String st) => switch (st) {
    'ok' => _('OK', 'متحقق'),
    'waived' => _('Waived', 'متنازَل عنه'),
    'failed' => _('Failed', 'فشل'),
    _ => _('Missing', 'ناقص'),
  };

  // Isolation and detection
  String get isolation => _('Isolation', 'العزل');
  String tierLabel(String tier) => tier == 'container' ? _('Container', 'حاوية') : _('Host', 'المضيف');
  String tierLead(String tier) => tier == 'container'
      ? _(
          'The code is mounted into a container; secrets are passed when a process starts, never baked into an image.',
          'يُربط الكود داخل حاوية؛ وتُمرَّر الأسرار عند بدء العملية، ولا تُحفظ في صورة.',
        )
      : _('Commands run on this computer inside the OS sandbox.', 'تعمل الأوامر على هذا الحاسوب داخل عزل النظام.');
  String isolationSource(String src) => switch (src) {
    'plan' => _('MIMAR+ raised it', 'رفعه مِعْمار+'),
    'user' => _('you set it', 'ضبطته أنت'),
    'project' => _('the project\'s setting', 'إعداد المشروع'),
    _ => _('the default', 'الافتراضي'),
  };
  String get neverLowers => _('NASAQ never lowers isolation on its own.', 'لا يخفّض نسق العزل من تلقاء نفسه.');
  String get installedNotRunning => _('installed, not running', 'مثبّت ولا يعمل');
  String get notInstalled => _('not installed', 'غير مثبّت');
  String get noDistros => _('no distributions', 'لا توزيعات');
  String sandboxState(String st) => switch (st) {
    'enforced' => _('OS sandbox: enforced', 'عزل النظام: مُطبَّق'),
    'unavailable' => _('OS sandbox: unavailable', 'عزل النظام: غير متاح'),
    _ => _('OS sandbox: not on this system', 'عزل النظام: غير موجود في هذا النظام'),
  };
  String get isolationBlockedTitle => _('The container tier can\'t run here yet', 'لا يمكن تشغيل طبقة الحاوية هنا بعد');
  String get isolationBlockedLead => _(
    'Neither Docker nor Podman is running. Choose what to do; NASAQ won\'t pick for you.',
    'لا يعمل Docker ولا Podman. اختر ما تفعله؛ لن يختار نسق عنك.',
  );
  String envOptionLabel(String id) => switch (id) {
    'guide' => _('Install Docker Desktop or Podman, then plan again', 'ثبّت Docker Desktop أو Podman ثم خطّط مجددًا'),
    'switch_to_host' => _('Use the host tier for this project', 'استخدم طبقة المضيف لهذا المشروع'),
    'cancel' => _('Cancel the environment setup', 'ألغِ إعداد البيئة'),
    _ => id,
  };
  String get useHostTier => _('Use the host tier', 'استخدام طبقة المضيف');
  String get useContainerTier => _('Use a container', 'استخدام حاوية');
  String get keepContainer => _('Keep the container', 'إبقاء الحاوية');
  String get switchToHostTitle => _('Lower isolation to the host tier?', 'خفض العزل إلى طبقة المضيف؟');
  String switchToHostBody(bool raisedByPlan) => raisedByPlan
      ? _(
          'MIMAR+ asked for a container for this request. On the host tier, commands run on this computer in the OS sandbox. NASAQ does this only because you say so, and records it.',
          'طلب مِعْمار+ حاوية لهذا الطلب. في طبقة المضيف تعمل الأوامر على هذا الحاسوب داخل عزل النظام. يفعل نسق ذلك لأنك طلبته فقط، ويسجّله.',
        )
      : _(
          'Commands will run on this computer in the OS sandbox instead of a container.',
          'ستعمل الأوامر على هذا الحاسوب داخل عزل النظام بدل الحاوية.',
        );
  String get detectedTitle => _('On this computer', 'على هذا الحاسوب');
  String get detecting => _('Detecting…', 'جارٍ الاكتشاف…');
  String get detectAgain => _('Detect again', 'اكتشاف مجددًا');
  String get checkDrift => _('Check drift', 'فحص الانحراف');
  String get noLockYet => _('No env.lock yet: nothing to compare.', 'لا يوجد env.lock بعد: لا شيء للمقارنة.');
  String get noDrift => _('Matches env.lock.', 'يطابق env.lock.');
  String driftTitle(int n) => _(
    n == 1 ? '1 difference from env.lock' : '$n differences from env.lock',
    n == 1 ? 'اختلاف واحد عن env.lock' : '$n اختلافات عن env.lock',
  );
  String driftKind(String k) => switch (k) {
    'changed' => _('Changed', 'تغيّر'),
    'missing' => _('Missing', 'مفقود'),
    'stopped' => _('Stopped', 'متوقف'),
    'unpinned' => _('Unpinned', 'غير مثبّت الإصدار'),
    _ => k,
  };
  String toolSource(String src) => switch (src) {
    'managed' => _('Managed by NASAQ, for this user', 'يديره نسق، لهذا المستخدم'),
    'system' => _('Installed on the system', 'مثبّت على النظام'),
    _ => _('Not found', 'غير موجود'),
  };
  String toolSourceShort(String src) => switch (src) {
    'managed' => _('managed', 'مُدار'),
    'system' => _('system', 'النظام'),
    _ => _('missing', 'مفقود'),
  };

  String get on => _('On', 'مفعّل');
  String get off => _('Off', 'متوقف');

  // Existing projects (M7): reconcile
  String get projectStatus => _('Project status', 'حالة المشروع');
  String get projectIsReady => _('Ready', 'جاهز');
  String get projectNotReady => _('Needs a look', 'يحتاج نظرة');
  String checkedAgo(String when) => _('Checked $when', 'فُحص $when');
  String get refreshStatus => _('Check the project again', 'فحص المشروع مجددًا');
  String get detachedHead => _('detached HEAD', 'HEAD منفصل');
  String aheadBehind(int ahead, int behind) => _(
    [if (ahead > 0) '$ahead ahead', if (behind > 0) '$behind behind'].join(', '),
    [if (ahead > 0) 'متقدّم بـ $ahead', if (behind > 0) 'متأخّر بـ $behind'].join('، '),
  );
  String get noGit => _('Not a Git repository', 'ليس مستودع Git');
  String uncommittedCount(int n) => _(
    n == 0 ? 'Nothing uncommitted' : (n == 1 ? '1 uncommitted change' : '$n uncommitted changes'),
    n == 0 ? 'لا تغييرات غير محفوظة' : (n == 1 ? 'تغيير واحد غير محفوظ' : '$n تغييرات غير محفوظة'),
  );
  String get noLivePlan => _('No live plan', 'لا خطة سارية');
  String livePlanRev(int rev, int bricks) =>
      _('Plan rev $rev · $bricks bricks', 'الخطة: المراجعة $rev · $bricks لبنات');
  String inFlightCount(int n) => _(
    n == 0 ? 'No brick in flight' : (n == 1 ? '1 brick in flight' : '$n bricks in flight'),
    n == 0 ? 'لا لبنات قيد التنفيذ' : (n == 1 ? 'لبنة واحدة قيد التنفيذ' : '$n لبنات قيد التنفيذ'),
  );
  String driftCount(int n) => _(
    n == 0 ? 'No drift' : (n == 1 ? '1 drift from env.lock' : '$n drifts from env.lock'),
    n == 0 ? 'لا انحراف' : (n == 1 ? 'انحراف واحد عن env.lock' : '$n انحرافات عن env.lock'),
  );
  String moreIssues(int n) => _('$n more', '$n أخرى');
  String get issuesTitle => _('What deserves a look', 'ما يستحق نظرة');
  String get uncommittedTitle => _('Uncommitted changes', 'تغييرات غير محفوظة');
  String gitChange(String st) => switch (st) {
    'modified' => _('Modified', 'معدَّل'),
    'added' => _('Added', 'مضاف'),
    'deleted' => _('Deleted', 'محذوف'),
    'renamed' => _('Renamed', 'أُعيدت تسميته'),
    'untracked' => _('Untracked', 'غير متتبَّع'),
    'conflicted' => _('Conflict', 'تعارض'),
    _ => st,
  };
  String get listTruncated => _('The list stops at 200.', 'تتوقف القائمة عند 200.');
  String get inFlightTitle => _('Bricks in flight', 'لبنات قيد التنفيذ');
  String get envDriftTitle => _('Drift from env.lock', 'الانحراف عن env.lock');
  String get assignAgainTitle => _('Assign again', 'تحتاج إعادة توزيع');
  String get notAProjectTitle => _('This folder isn\'t a NASAQ project yet', 'هذا المجلد ليس مشروع نسق بعد');
  String get notAProjectLead => _(
    'NASAQ can read the repository, describe what it finds and propose a NASAQ.md and a first plan for you to approve.',
    'يستطيع نسق قراءة المستودع ووصف ما يجده واقتراح NASAQ.md وخطة أولى لتعتمدها.',
  );
  String get nothingChangesBeforeApproval => _(
    'Nothing in the repository changes before you approve. The proposal is kept in NASAQ\'s data folder.',
    'لا يتغيّر شيء في المستودع قبل أن تعتمد. يُحفظ الاقتراح في مجلد بيانات نسق.',
  );
  String get adoptRepository => _('Adopt this repository', 'اعتماد هذا المستودع في نسق');
  String get adoptShort => _('Adopt', 'الاعتماد');

  // Adoption
  String get adoptLead => _(
    'NASAQ looked at the files without running any of them. Check what it found, edit the NASAQ.md draft, then approve.',
    'اطّلع نسق على الملفات دون تشغيل أي منها. راجع ما وجده، وعدّل مسودة NASAQ.md، ثم اعتمد.',
  );
  String get discoverTitle => _('Discover the repository', 'استكشاف المستودع');
  String get discoverLead => _(
    'Languages, build systems, test commands, layout, instruction files, CI and the names in .env.example. It takes a few seconds.',
    'اللغات وأنظمة البناء وأوامر الاختبار والبنية وملفات التعليمات وCI والأسماء في .env.example. يستغرق ثوانيَ قليلة.',
  );
  String get discovering => _('Discovering…', 'جارٍ الاستكشاف…');
  String get discoverRepository => _('Discover repository', 'استكشاف المستودع');
  String get discoverAgain => _('Discover again', 'استكشاف مجددًا');
  String get proposedNasaqMd => _('Proposed project rules', 'قواعد المشروع المقترحة');
  String get editedByYou => _('Edited by you', 'عدّلتها أنت');
  String get editDraft => _('Edit', 'تحرير');
  String get previewDraft => _('Preview', 'معاينة');
  String get nasaqMdExists =>
      _('The repository has a NASAQ.md already: it stays as it is.', 'في المستودع ملف NASAQ.md أصلًا: يبقى كما هو.');
  String get approvalWrites => _('What approval writes', 'ما يكتبه الاعتماد');
  String get firstPlanTitle => _('First plan: one pillar per area', 'الخطة الأولى: ركيزة لكل منطقة');
  String get repoChangedTitle => _('The repository changed since discovery', 'تغيّر المستودع منذ الاستكشاف');
  String get adoptNotAllowed =>
      _('An agent can\'t approve an adoption it started', 'لا يعتمد الوكيل اعتمادًا بدأه بنفسه');
  String get approveAdoption => _('Approve adoption', 'اعتماد المستودع');
  String get approveWithMyEdits => _('Approve with my edits', 'اعتماد مع تعديلاتي');
  String get approveOriginal => _('Approve the original draft', 'اعتماد المسودة الأصلية');
  String get resetDraft => _('Undo my edits', 'تراجع عن تعديلاتي');
  String get cancelAdopt => _('Cancel adoption', 'إلغاء الاعتماد');
  String get cancelAdoptTitle => _('Cancel this adoption?', 'إلغاء هذا الاعتماد؟');
  String get cancelAdoptBody =>
      _('The proposal is deleted. The repository was never changed.', 'يُحذف الاقتراح. لم يتغيّر المستودع قط.');
  String get keepProposal => _('Keep proposal', 'إبقاء الاقتراح');
  String get adoptApprovalNote => _(
    'Approving is gate G1 for the first plan. Then NASAQ writes the files above, plans and sets up the environment, and commits only the files it wrote.',
    'الاعتماد هو البوابة G1 للخطة الأولى. بعده يكتب نسق الملفات أعلاه، ويخطّط للبيئة ويجهّزها، ولا يحفظ إلا الملفات التي كتبها.',
  );
  String get noneFound => _('None found', 'لم يُعثر على شيء');
  String get discoveredTitle => _('What NASAQ found', 'ما وجده نسق');
  String filesCount(int n) => _(n == 1 ? '1 file' : '$n files', n == 1 ? 'ملف واحد' : '$n ملفات');
  String get languagesTitle => _('Languages', 'اللغات');
  String langShare(double share, int files) =>
      _('${(share * 100).round()}% · $files', '${(share * 100).round()}٪ · $files');
  String get buildSystemsTitle => _('Build systems', 'أنظمة البناء');
  String get packageManagersTitle => _('Package managers', 'مديرو الحزم');
  String get testCommandsTitle => _('Test commands', 'أوامر الاختبار');
  String get fromFile => _('from', 'من');
  String get layoutTitle => _('Layout', 'البنية');
  String layoutKind(String k) => switch (k) {
    'source' => _('source', 'مصدر'),
    'tests' => _('tests', 'اختبارات'),
    'docs' => _('docs', 'توثيق'),
    'config' => _('config', 'إعدادات'),
    'ci' => _('CI', 'CI'),
    'assets' => _('assets', 'أصول'),
    _ => _('other', 'أخرى'),
  };
  String get areasTitle => _('Major areas', 'المناطق الرئيسية');
  String get instructionFilesTitle => _('Instruction files and README', 'ملفات التعليمات وREADME');
  String linesCount(int n) => _(n == 1 ? '1 line' : '$n lines', n == 1 ? 'سطر واحد' : '$n أسطر');
  String get adoptSuspiciousTitle => _(
    'Lines that try to instruct an AI: listed, never followed',
    'أسطر تحاول توجيه الذكاء الاصطناعي: مُدرجة ولا تُتّبع',
  );
  String get ciTitle => _('CI', 'CI');
  String ciJobs(int n) => _(n == 1 ? '1 job:' : '$n jobs:', n == 1 ? 'مهمة واحدة:' : '$n مهام:');
  String get envNamesTitle => _('Variables in .env.example', 'المتغيرات في .env.example');
  String get namesOnly => _('Names only: values are never read.', 'الأسماء فقط: لا تُقرأ القيم أبدًا.');
  String get gitTitle => _('Git', 'Git');
  String get adoptEnvironmentTitle => _('Environment', 'البيئة');
  String runtimeSource(String src) => switch (src) {
    'project' => _('from the project', 'من المشروع'),
    'system' => _('on this computer', 'على هذا الحاسوب'),
    _ => _('missing', 'مفقود'),
  };
  String get detectedWithoutRunning => _(
    'Detected from the project\'s files and PATH, without installing or running anything.',
    'اكتُشفت من ملفات المشروع وPATH دون تثبيت أو تشغيل أي شيء.',
  );
  String get skippedTitle => _('Not read', 'لم يُقرأ');
  String get adoptedTitle => _('The repository is a NASAQ project now', 'صار المستودع مشروع نسق');
  String adoptedEnv(int steps, {required bool approved}) => approved
      ? _(
          'Environment planned ($steps steps), approved: apply it from Environment',
          'خُطّطت البيئة ($steps خطوات) ووُوفق عليها: طبّقها من البيئة',
        )
      : _(
          'Environment planned ($steps steps): waiting for G3 in Environment',
          'خُطّطت البيئة ($steps خطوات): بانتظار G3 في البيئة',
        );
  String adoptedEnvFailed(String error) => _('Environment not planned: $error', 'لم تُخطَّط البيئة: $error');
  String baselineFailed(String error) => _('No baseline commit: $error', 'لا إيداع أساسي: $error');
  String get baselineCommit => _('Baseline commit', 'الإيداع الأساسي');
  String writtenFiles(int n) => _('Written ($n)', 'كُتب ($n)');

  // Classification, impact and conflicts
  String changeType(String t) => switch (t) {
    'hotfix' => _('Hotfix', 'إصلاح عاجل'),
    'addition' => _('Addition', 'إضافة'),
    'new_feature' => _('New feature', 'ميزة جديدة'),
    'change' => _('Change', 'تعديل'),
    'scope_change' => _('Scope change', 'تغيير النطاق'),
    'foundation_change' => _('Foundation change', 'تغيير في الأساس'),
    'new_project' => _('New project', 'مشروع جديد'),
    'feature' => _('Feature', 'ميزة'),
    'fix' => _('Fix', 'إصلاح'),
    _ => t,
  };
  String get changeTypeTitle => _('Change', 'نوع التغيير');
  String get laneTitle => _('Lane', 'المسار');
  String laneLabel(String l) => l == 'fast' ? _('Fast lane', 'المسار السريع') : _('Normal lane', 'المسار العادي');
  String get decidedBy => _('Type decided by', 'حدّد النوعَ');
  String get decidedByRules => _('the rules', 'القواعد');
  String get laneWhyFast => _('Why it takes the fast lane', 'لماذا يأخذ المسار السريع');
  String get laneWhyNormal => _('Why it takes the normal lane', 'لماذا يأخذ المسار العادي');
  String get matchesTitle => _('Plan nodes it matches', 'عقد الخطة المطابقة');
  String matchScore(double v) => _('${(v * 100).round()}% match', 'تطابق ${(v * 100).round()}٪');
  String get impactTitle => _('Impact', 'الأثر');
  String get impactEmpty => _('It touches nothing in the plan yet.', 'لا يمسّ شيئًا في الخطة بعد.');
  String get impactNone =>
      _('The project has no plan yet: nothing to compare with.', 'لا خطة للمشروع بعد: لا شيء للمقارنة.');
  String impactCounts(int nodes, int files, int contracts) {
    String en(int n, String one, String many) => n == 1 ? '1 $one' : '$n $many';
    return _(
      [en(nodes, 'node', 'nodes'), en(files, 'file', 'files'), en(contracts, 'contract', 'contracts')].join(' · '),
      [
        nodes == 1 ? 'عقدة واحدة' : '$nodes عقد',
        files == 1 ? 'ملف واحد' : '$files ملفات',
        contracts == 1 ? 'عقد واجهة واحد' : '$contracts عقود واجهات',
      ].join(' · '),
    );
  }

  String deltaOf(int base, int rev) => _('Delta on rev $base → rev $rev', 'فرق على المراجعة $base ← $rev');
  String get impactNodes => _('Affected plan nodes', 'عقد الخطة المتأثرة');
  String get impactFiles => _('Files', 'الملفات');
  String get impactContracts => _('Contracts', 'العقود');
  String conflictsTitle(int n) => _(
    n == 1 ? '1 conflict with a brick in flight' : '$n conflicts with bricks in flight',
    n == 1 ? 'تعارض واحد مع لبنة قيد التنفيذ' : '$n تعارضات مع لبنات قيد التنفيذ',
  );
  String openConflicts(int n) => _(
    n == 1 ? '1 conflict waits for you' : '$n conflicts wait for you',
    n == 1 ? 'تعارض واحد بانتظارك' : '$n تعارضات بانتظارك',
  );
  String get overlapsInFlight => _('overlaps', 'يتداخل مع');
  String get overlapOn => _('on', 'في');
  String conflictResolution(String resolution, bool applied, String inFlight) => resolution == 'depend'
      ? (applied
            ? _('Now waits for $inFlight', 'ينتظر الآن $inFlight')
            : _('Will wait for $inFlight', 'سينتظر $inFlight'))
      : (applied ? _('Decided at G1', 'حُسم في G1') : _('Waits for you at G1', 'بانتظارك في G1'));
  String get fastLaneEligible =>
      _('Policy can approve this on the fast lane', 'تستطيع السياسة اعتماده في المسار السريع');
  String get fastLaneNotEligible => _('Not on the fast lane: a person decides', 'ليس في المسار السريع: يقرّر شخص');
  String get deltaTitle => _('What this revision changes', 'ما تغيّره هذه المراجعة');
  String deltaFrom(int from) => _('What changes since rev $from', 'ما تغيّر منذ المراجعة $from');
  String assignDeltaFrom(int from) => _('What this adds since MIMAR+ rev $from', 'ما تضيفه منذ مراجعة معمار+ $from');
  String addedCost(double v) => _('Adds ${usd(v)}', 'يضيف ${usd(v)}');
  String estimatedNow(double v) => _('Estimate ${usd(v)}', 'التقدير ${usd(v)}');
  String keptBricks(int n) => _('$n kept as they were', '$n بقيت كما هي');
  String get deltaNew => _('New', 'جديدة');
  String get deltaChanged => _('Changed', 'تغيّرت');
  String get deltaReassigned => _('Reassigned', 'أُعيد توزيعها');
  String get newRequirements => _('New requirements', 'متطلبات جديدة');
  String get nothingNewRequired => _('Nothing new to install or connect.', 'لا شيء جديد للتثبيت أو الربط.');
  String requirementKind(String k) => switch (k) {
    'runtimes' => _('Runtimes', 'بيئات التشغيل'),
    'system_tools' => _('System tools', 'أدوات النظام'),
    'hiraf' => _('Hiraf', 'الحِرف'),
    'connections' => _('Connections', 'الوصلات'),
    'to_connect' => _('To connect', 'للربط'),
    'mcp_servers' => _('MCP servers', 'خوادم MCP'),
    'services' => _('Services', 'الخدمات'),
    'ports' => _('Ports', 'المنافذ'),
    _ => k,
  };
  String get fullDiff => _('Full diff', 'الفرق كاملًا');
  String get envDiffTitle => _('The environment difference', 'فرق البيئة');

  /// An amount in dollars with up to four decimals (a flow's model calls).
  String usdPrecise(double v) {
    final t = v == 0 ? '\$0' : '\$${v.toStringAsFixed(v < 0.01 ? 4 : 2)}';
    return isArabic ? '\u2066$t\u2069' : t;
  }

  // The flow (run to ready)
  String get runToReady => _('Run to ready', 'التشغيل حتى الجاهزية');
  String get runToReadyLead => _(
    'Plans, assigns and sets up the environment for this request, as far as policy lets it. It stops at a gate that waits for you.',
    'يخطّط لهذا الطلب ويوزّعه ويجهّز بيئته، بقدر ما تسمح السياسة. يتوقف عند بوابة تنتظرك.',
  );
  String get runAgainToReady => _('Run to ready again', 'التشغيل حتى الجاهزية مجددًا');
  String get flowTitle => _('Run to ready', 'التشغيل حتى الجاهزية');
  String flowStage(String st) => switch (st) {
    'istilam' || 'intake' => _('Intake', 'الاستلام'),
    'plan' => _('Plan', 'التخطيط'),
    'assign' => _('Assign', 'التوزيع'),
    'init' => _('Environment', 'البيئة'),
    _ => st,
  };
  String get flowRunning => _('Running…', 'قيد التشغيل…');
  String get flowNotReached => _('Not reached', 'لم يُبلغ');
  String flowOutcome(String o) => switch (o) {
    'ready' => _('Ready', 'جاهز'),
    'waiting' => _('Waiting for a gate', 'بانتظار بوابة'),
    'needs_input' => _('Needs your answer', 'يحتاج إجابتك'),
    'send_back' => _('Sent back', 'أُعيد'),
    'failed' => _('Failed', 'فشل'),
    _ => o,
  };
  String seconds(String n) => _('$n s', '$n ث');
  String minutesSeconds(int m, int sec) => _('$m m $sec s', '$m د $sec ث');
  String inModels(String d) => _('$d in models', '$d في النماذج');
  String flowTotals(String ms, String modelMs, double cost) => _(
    'In all $ms · $modelMs in model calls · ${usdPrecise(cost)}',
    'المجموع $ms · $modelMs في استدعاءات النماذج · ${usdPrecise(cost)}',
  );
  String get flowAllByPolicy => _('Every gate was approved by policy.', 'اعتمدت السياسة كل البوابات.');
  String flowStoppedAtGate(String gate, String stage) =>
      _('Stopped at $gate after $stage', 'توقّف عند $gate بعد $stage');
  String flowStoppedAt(String stage) => _('Stopped after $stage', 'توقّف بعد $stage');
  String reviewGate(String gate) => _('Review $gate', 'مراجعة $gate');

  // Canvas C7: history, compare, filters
  String monthShort(int m) => isArabic
      ? const [
          'يناير',
          'فبراير',
          'مارس',
          'أبريل',
          'مايو',
          'يونيو',
          'يوليو',
          'أغسطس',
          'سبتمبر',
          'أكتوبر',
          'نوفمبر',
          'ديسمبر',
        ][m - 1]
      : const ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'][m - 1];
  String get historyTitle => _('History', 'السجل');
  String get showHistory => _('History', 'السجل');
  String get historyNow => _('Now', 'الآن');
  String get historyNowLead => _('The plan as it is now.', 'الخطة كما هي الآن.');
  String get backToNow => _('Back to now', 'العودة إلى الآن');
  String get closeHistory => _('Close history', 'إغلاق السجل');
  String get historyEmpty => _('Nothing in the history yet.', 'لا شيء في السجل بعد.');
  String historyKind(String k) => switch (k) {
    'request' => _('Request', 'طلب'),
    'plan' => _('Plan', 'خطة'),
    'assign' => _('MIMAR+', 'معمار+'),
    'env' => _('Environment', 'بيئة'),
    'gate' => _('Gate', 'بوابة'),
    'readiness' => _('Readiness', 'جاهزية'),
    'flow' => _('Flow', 'تشغيل'),
    _ => k,
  };
  String get planAt => _('Plan', 'الخطة');
  String get assignAt => _('MIMAR+', 'معمار+');
  String get envAt => _('Environment', 'البيئة');
  String get readinessAt => _('Readiness', 'الجاهزية');
  String get gateNotYet => _('not yet', 'ليس بعد');
  String gateDecision(String d) => switch (d) {
    'approve' => _('Approved', 'اعتُمدت'),
    'approve_with_edits' => _('Approved with edits', 'اعتُمدت مع تعديلات'),
    'send_back' => _('Sent back', 'أُعيدت'),
    'cancel' => _('Cancelled', 'أُلغيت'),
    _ => d,
  };
  String gateDecisionAt(String decision, int? rev, String by) =>
      [gateDecision(decision), if (rev != null) revLabel(rev), if (by.isNotEmpty) by].join(' · ');
  String revisionKind(String k) => switch (k) {
    'assign' => _('MIMAR+', 'معمار+'),
    'env' => _('Environment', 'البيئة'),
    _ => _('Plan', 'الخطة'),
  };
  String get compareThese => _('Compare', 'مقارنة');
  String compareKindTitle(String kind, int from, int to) =>
      _('$kind: rev $from → rev $to', '$kind: المراجعة $from ← $to');
  String stepsAdded(int n) =>
      _(n == 1 ? '1 step added' : '$n steps added', n == 1 ? 'أُضيفت خطوة واحدة' : '$n خطوات أُضيفت');
  String stepsRemoved(int n) =>
      _(n == 1 ? '1 step removed' : '$n steps removed', n == 1 ? 'أُزيلت خطوة واحدة' : '$n خطوات أُزيلت');
  String stepsChanged(int n) =>
      _(n == 1 ? '1 step changed' : '$n steps changed', n == 1 ? 'تغيّرت خطوة واحدة' : '$n خطوات تغيّرت');
  String get stepField => _('Step · field', 'الخطوة · الحقل');
  String get filters => _('Filters', 'التصفية');
  String filterMatches(int n, int total) => _('$n of $total bricks', '$n من $total لبنات');
  String get clearFilters => _('Clear filters', 'مسح التصفية');
  String get facetNone => _('None', 'بلا');
  String facetName(String f) => switch (f) {
    'status' => _('State', 'الحالة'),
    'pillar' => _('Pillar', 'الركيزة'),
    'feature' => _('Feature', 'الميزة'),
    'role' => _('Role', 'الدور'),
    'model' => _('Model', 'النموذج'),
    'route' => _('Route', 'المسار'),
    'wave' => _('Wave', 'الموجة'),
    'risk' => _('Risk', 'الخطر'),
    _ => f,
  };

  // Execution (Al-Banna, Al-Mudaqqiq)
  String get runView => _('Run', 'التنفيذ');
  String get runLead => _(
    'Al-Banna builds one brick in its own worktree. Al-Mudaqqiq checks it in a clean checkout and reviews it on a different model. You decide its gate; your branch is never touched.',
    'يبني البنّاء لبنة واحدة في نسخة عمل خاصة بها. ويفحصها المدقِّق في نسخة نظيفة ويراجعها بنموذج آخر. وأنت تقرر بوابتها؛ ولا يُمسّ فرعك أبدًا.',
  );
  String get noBrickRunYet => _('No run yet', 'لا تشغيل بعد');
  String get noRunLead => _(
    'Pick a ready brick to build it. The work goes to a run branch, never to your own.',
    'اختر لبنة جاهزة لتُبنى. يذهب العمل إلى فرع تشغيل، لا إلى فرعك.',
  );
  String get executionUnsupported => _(
    'This engine can\'t build bricks yet (M8). Update nasaq to run them here.',
    'هذا المحرك لا يبني اللبنات بعد (M8). حدّث nasaq لتشغيلها هنا.',
  );
  String runStatus(String st) => switch (st) {
    'running' => _('Running', 'قيد التشغيل'),
    'waiting' => _('Waiting for you', 'بانتظارك'),
    'paused' => _('Paused', 'موقوف مؤقتًا'),
    'stopped' => _('Stopped', 'متوقف'),
    'done' => _('Done', 'منتهٍ'),
    'blocked' => _('Blocked', 'معلّق'),
    'failed' => _('Failed', 'فشل'),
    'next_day' => runNextDay,
    _ => st,
  };
  String get stopRun => _('Stop after this step', 'الإيقاف بعد هذه الخطوة');
  String get stoppingRun => _('Stopping after the current step…', 'سيتوقف بعد الخطوة الحالية…');
  String get runBranch => _('Run branch', 'فرع التشغيل');
  String runCost(String spent, String? cap) => cap == null ? spent : _('$spent of $cap', '$spent من $cap');
  String get unpricedRunNote => _('A model call had no known price', 'استدعاء نموذج بلا سعر معروف');
  String get reviewQueue => _('Waiting for you', 'بانتظارك');
  String get reviewQueueEmpty => _('Nothing waits for you.', 'لا شيء بانتظارك.');
  String get readyToBuild => _('Ready to build', 'جاهزة للبناء');
  String get readyToBuildEmpty =>
      _('No brick is ready: approve G1, G2 and G3 first.', 'لا لبنة جاهزة: اعتمد G1 وG2 وG3 أولًا.');
  String get inThisRun => _('In this run', 'في هذا التشغيل');
  String get selectBrickToRun =>
      _('Select a brick to see its build, checks and review.', 'اختر لبنة لترى بناءها وفحوصها ومراجعتها.');
  String buildBrickOn(String brick, String branch) => _('Build $brick on $branch', 'بناء $brick على $branch');
  String buildBrick(String brick) => _('Build $brick', 'بناء $brick');
  String get checkBeforeStart => _('Check it can start', 'التحقق من إمكان البدء');
  String get preflightTitle => _('Before it starts', 'قبل البدء');
  String get cantStartYet => _('It can\'t start yet', 'لا يمكن البدء بعد');
  String get plannedChecks => _('Checks Al-Mudaqqiq will run', 'الفحوص التي سيجريها المدقِّق');
  String get builderRole => _('Al-Banna builds with', 'يبني البنّاء بـ');
  String get reviewerRole => _('Al-Mudaqqiq reviews with', 'يراجع المدقِّق بـ');
  String autonomyMode(int? autonomy, String mode) => [
    if (autonomy != null) _('Autonomy $autonomy', 'الاستقلالية $autonomy'),
    if (mode == 'ask')
      _('asks before each write', 'يستأذن قبل كل كتابة')
    else if (mode.isNotEmpty)
      _('works on its own', 'يعمل وحده'),
  ].join(' · ');
  String get sameModelTitle => _('Reviewed on the same model', 'رُوجعت بالنموذج نفسه');
  String get sameModelLead => _(
    'Only one model is connected, so the review ran on the builder\'s model. The gate was raised: a person reviews this brick.',
    'لا يتصل إلا نموذج واحد، فجرت المراجعة بنموذج البنّاء نفسه. فرُفعت البوابة: يراجع شخصٌ هذه اللبنة.',
  );
  String brickAttemptOf(int attempt, int? max) => max == null
      ? _('Attempt $attempt', 'المحاولة $attempt')
      : _('Attempt $attempt of $max', 'المحاولة $attempt من $max');
  String get buildSteps => _('The build', 'البناء');
  String get buildStepsEmpty => _('Steps appear here as Al-Banna works.', 'تظهر الخطوات هنا أثناء عمل البنّاء.');
  String get buildStepsEarlier => _(
    'Steps of earlier sessions aren\'t kept here; the evidence has the commits.',
    'لا تُحفظ هنا خطوات الجلسات السابقة؛ الأدلة فيها الإيداعات.',
  );
  String committed(String sha) => _('Committed $sha', 'أُودِع $sha');
  String refusedStep(String subject, String reason) => _('Refused $subject: $reason', 'رُفض $subject: $reason');
  String buildRetryStep(int attempt, int secs, String error) =>
      _('Retry $attempt in $secs s: $error', 'إعادة $attempt بعد $secs ث: $error');
  String limitReached(String limit) => _('Limit reached: ${limitName(limit)}', 'بلغ الحد: ${limitName(limit)}');
  String limitName(String l) => switch (l) {
    'turns' => _('turns', 'الدورات'),
    'cost_usd' => _('cost', 'التكلفة'),
    'minutes' || 'time' => _('time', 'الوقت'),
    _ => l,
  };
  String get handedOver => _('Al-Banna handed it over', 'سلّمها البنّاء');
  String get askFirstTitle => _('Al-Banna asks first', 'يستأذن البنّاء أولًا');
  String get allowOnce => _('Allow once', 'السماح مرة');
  String get allowAlways => _('Allow for this brick', 'السماح لهذه اللبنة');
  String get denyStep => _('Deny', 'رفض');
  String get limits => _('Limits', 'الحدود');
  String get turnsLabel => _('Turns', 'الدورات');
  String get costLabelShort => _('Cost', 'التكلفة');
  String get timeLabel => _('Time', 'الوقت');
  String ofMax(String used, String? max) => max == null ? used : _('$used of $max', '$used من $max');
  String secsShort(int secs) =>
      secs < 60 ? _('$secs s', '$secs ث') : _('${secs ~/ 60} min ${secs % 60} s', '${secs ~/ 60} د ${secs % 60} ث');
  String tokensInOut(String input, String output) => _('$input in · $output out', '$input داخل · $output خارج');
  String get checksTitle => _('Checks', 'الفحوص');
  String get selfCheck => _('Al-Banna\'s self-check', 'فحص البنّاء الذاتي');
  String get cleanCheckout => _('In a clean checkout', 'في نسخة نظيفة');
  String get checksPending => _('Checks run once Al-Banna hands over.', 'تجري الفحوص بعد أن يسلّم البنّاء.');
  String checkKind(String k) => switch (k) {
    'acceptance' => _('Acceptance', 'معيار القبول'),
    'project' => _('Project checks', 'فحوص المشروع'),
    'touch_set' => _('Touch set', 'نطاق التعديل'),
    'forbidden_paths' => _('Protected paths', 'المسارات المحمية'),
    'secret_scan' => _('Secret scan', 'فحص الأسرار'),
    'false_fix' => _('False-fix detection', 'كشف الإصلاح الزائف'),
    'diff_size' => _('Diff size', 'حجم الفرق'),
    _ => k,
  };
  String checkOutcome({required bool ok, required bool warning}) => ok
      ? _('Passed', 'نجح')
      : warning
      ? _('Warning', 'تنبيه')
      : _('Failed', 'فشل');
  String exitCode(int code) => _('exit $code', 'الخروج $code');
  String get timedOut => _('timed out', 'انتهت المهلة');
  String checksSummary(int passed, int failed, int warned) => [
    _('$passed passed', '$passed نجح'),
    if (failed > 0) _('$failed failed', '$failed فشل'),
    if (warned > 0) _('$warned warnings', '$warned تنبيهات'),
  ].join(' · ');
  String get reviewTitle => _('Review', 'المراجعة');
  String reviewVerdict(String v) => switch (v) {
    'pass' => _('Passed the review', 'اجتازت المراجعة'),
    'rework' => _('Needs rework', 'تحتاج إعادة عمل'),
    _ => v,
  };
  String reviewSkipped(String why) => _('No review: $why', 'بلا مراجعة: $why');
  String acceptanceVerdict(String v) => switch (v) {
    'met' => _('Met', 'مستوفى'),
    'not_met' => _('Not met', 'غير مستوفى'),
    _ => _('Unclear', 'غير واضح'),
  };
  String acceptanceItem(int n) => _('Item $n', 'البند $n');
  String get missingTests => _('Missing tests', 'اختبارات ناقصة');
  String get reviewRisks => _('Risks', 'المخاطر');
  String get falseFixSuspected => _('The reviewer suspects a false fix', 'يشتبه المراجع في إصلاح زائف');
  String get reviewPending => _('The review runs once every check passes.', 'تجري المراجعة بعد نجاح كل الفحوص.');
  String builtAndReviewed(String builder, String reviewer) =>
      _('Built by $builder · reviewed by $reviewer', 'بناها $builder · راجعها $reviewer');
  String brickGateTitle(String gate) => switch (gate) {
    'approve_before' => _('Approve before the build', 'الاعتماد قبل البناء'),
    'approve_after' => _('Approve the outcome', 'اعتماد النتيجة'),
    _ => _('Review the brick', 'مراجعة اللبنة'),
  };
  String brickGateStatus(String st) => switch (st) {
    'pending' => _('Not reached yet', 'لم تُبلغ بعد'),
    'awaiting' => _('Waiting for you', 'بانتظارك'),
    'approved' => _('Approved', 'اعتُمدت'),
    'sent_back' => _('Sent back', 'أُعيدت'),
    'cancelled' => _('Cancelled', 'أُلغيت'),
    _ => st,
  };
  String gateSource(String src) => switch (src) {
    'plan' => _('from the plan', 'من الخطة'),
    'risk' => _('for its risk', 'بسبب خطرها'),
    'same_model' => _('raised: one model', 'مرفوعة: نموذج واحد'),
    _ => src,
  };
  String approveAndMerge(String branch) => _('Approve and merge into $branch', 'اعتماد ودمج في $branch');
  String get approveAndBuild => _('Approve and start the build', 'اعتماد وبدء البناء');
  String get sendBackToBanna => _('Send back to Al-Banna', 'إعادة إلى البنّاء');
  String get sendBackNoteHint => _('What should Al-Banna change?', 'ما الذي يغيّره البنّاء؟');
  String sendBackTitle(String brick) => _('Send $brick back to Al-Banna', 'إعادة $brick إلى البنّاء');
  String get sendBackLead => _(
    'Your note goes to the next attempt, which starts at once from the last checkpoint.',
    'تذهب ملاحظتك إلى المحاولة التالية، وتبدأ فورًا من آخر نقطة حفظ.',
  );
  String get noteRequired => _('Write what should change.', 'اكتب ما الذي يجب تغييره.');
  String startAttempt(int n) => _('Start attempt $n', 'بدء المحاولة $n');
  String get retryNoteHint => _('A note for Al-Banna (optional)', 'ملاحظة للبنّاء (اختيارية)');
  String get skipBrick => _('Take out of the run', 'إخراج من التشغيل');
  String skipTitle(String brick) => _('Take $brick out of the run?', 'إخراج $brick من التشغيل؟');
  String get skipLead => _(
    'Its worktree is removed and its branch kept; the plan shows it ready again.',
    'تُزال نسخة عملها ويُحتفظ بفرعها؛ وتظهر في الخطة جاهزة من جديد.',
  );
  String get skipReasonHint => _('Why (required)', 'السبب (مطلوب)');
  String get reasonRequired => _('Give a reason.', 'اكتب السبب.');
  String get gateNotAllowed => _('Only a person decides this gate.', 'لا يقرر هذه البوابة إلا شخص.');
  String get gateConflict => _(
    'The brick moved on since this was shown. It has been read again.',
    'تغيّرت حالة اللبنة منذ عرضها. أُعيدت قراءتها.',
  );
  String get executionBusy => _('Another brick is running in this engine.', 'لبنة أخرى قيد التشغيل في هذا المحرك.');
  String whyInState(String state) => switch (state) {
    'blocked' => _('Why it is blocked', 'لماذا هي معلّقة'),
    _ => _('Why it went back', 'لماذا أُعيدت'),
  };
  String attemptOutcome(String o) => switch (o) {
    'handed_over' => _('Handed over', 'سُلّمت'),
    'max_turns' => _('Ran out of turns', 'نفدت الدورات'),
    'cost_cap' => _('Reached the cost cap', 'بلغت سقف التكلفة'),
    'time_limit' => _('Ran out of time', 'نفد الوقت'),
    'repeated_failure' => _('Failed the same way again', 'فشلت بالطريقة نفسها مجددًا'),
    'self_check_failed' => _('Its self-check failed', 'فشل فحصها الذاتي'),
    'no_changes' => _('Changed nothing', 'لم تغيّر شيئًا'),
    'stopped' => _('Stopped by you', 'أوقفتها أنت'),
    'failed' => _('Failed', 'فشلت'),
    'passed' => _('Passed', 'نجحت'),
    'blocked' => _('Blocked', 'عُلّقت'),
    _ => o,
  };
  String get evidenceTitle => _('Evidence', 'الأدلة');
  String get evidenceNone => _('No evidence yet: it is written after verification.', 'لا أدلة بعد: تُكتب بعد التحقق.');
  String diffSummary(int files, int added, int removed) => _(
    files == 1 ? '1 file · +$added −$removed' : '$files files · +$added −$removed',
    files == 1 ? 'ملف واحد · +$added −$removed' : '$files ملفات · +$added −$removed',
  );
  String diffStatus(String st) => switch (st) {
    'added' => _('added', 'مضاف'),
    'deleted' => _('deleted', 'محذوف'),
    'renamed' => _('renamed', 'معاد تسميته'),
    _ => _('modified', 'معدّل'),
  };
  String get commitsTitle => _('Commits', 'الإيداعات');
  String get showPatch => _('Show the patch', 'عرض الفرق');
  String get hidePatch => _('Hide the patch', 'إخفاء الفرق');
  String get patchTruncated => _('The patch was cut at 512 KB.', 'قُطع الفرق عند 512 ك.ب.');
  String costSplit(String builder, String reviewer, String total) => _(
    'Builder $builder · reviewer $reviewer · total $total',
    'البنّاء $builder · المراجع $reviewer · المجموع $total',
  );
  String timingsLine(String build, String verify, String review) =>
      _('Build $build · checks $verify · review $review', 'البناء $build · الفحوص $verify · المراجعة $review');
  String get reportTitle => _('Al-Banna\'s report', 'تقرير البنّاء');
  String get attemptsTitle => _('Attempts', 'المحاولات');
  String get contextCut => _('Cut from the context to fit', 'حُذف من السياق ليتسع');
  String get openInRun => _('Open in Run', 'فتح في التنفيذ');
  String get buildThisBrick => _('Build this brick', 'بناء هذه اللبنة');
  String alertBrickGate(String brick, String gate) => switch (gate) {
    'approve_before' => _(
      'Brick $brick waits for your approval before it is built',
      'اللبنة $brick تنتظر اعتمادك قبل بنائها',
    ),
    'approve_after' => _(
      'Brick $brick is merged into the run branch and waits for your approval',
      'دُمجت اللبنة $brick في فرع التشغيل وتنتظر اعتمادك',
    ),
    _ => _('Brick $brick waits for your review', 'اللبنة $brick تنتظر مراجعتك'),
  };
  String get reviewBrick => _('Review the brick', 'مراجعة اللبنة');
  String waitingSince(String ago) => _('Waiting $ago', 'تنتظر $ago');
  String reviewMinutes(int min) => _('$min min review', '$min د مراجعة');
  String runBricksCount(int n, int done) => _('$done of $n done', '$done من $n منجزة');

  // Waves (Al-Munassiq, M9)
  String get runWavesLead => _(
    'Al-Munassiq builds the plan in waves, several bricks at a time, and merges each into the run branch in order. It meters the budget and keeps going in the engine when you close this window.',
    'ينفّذ المنسِّق الخطة على موجات، عدة لبنات في وقت واحد، ويدمج كلًّا منها في فرع التشغيل بالترتيب. ويراقب الميزانية، ويواصل العمل في المحرك إن أغلقت هذه النافذة.',
  );
  String get pauseNewBricks => _('Pause new bricks', 'إيقاف بدء لبنات جديدة');
  String get resumeNewBricks => _('Resume new bricks', 'استئناف بدء اللبنات');
  String hostLabel(String kind, int? pid, bool alive) {
    if (!alive || kind.isEmpty) return _('No engine runs it now', 'لا محرك يشغّله الآن');
    final p = pid == null ? '' : ' · pid $pid';
    return switch (kind) {
      'service' => _('Runs in the engine service$p', 'يعمل في خدمة المحرك$p'),
      'terminal' => _('Runs in a terminal$p', 'يعمل في طرفية$p'),
      _ => _('Runs in the engine$p', 'يعمل في المحرك$p'),
    };
  }

  String get detachNote => _(
    'Closing this window doesn\'t stop the run: the engine keeps building, and the run is here when you come back.',
    'إغلاق هذه النافذة لا يوقف التشغيل: يواصل المحرك البناء، وتجد التشغيل هنا حين تعود.',
  );
  String get wholePlanTitle => _('The whole plan', 'الخطة كاملة');
  String get wholePlanLead => _(
    'Al-Munassiq builds every ready brick in waves, with parallel builders.',
    'يبني المنسِّق كل لبنة جاهزة على موجات، ببنّائين يعملون معًا.',
  );
  String get previewWholePlan => _('Preview a run of the whole plan', 'معاينة تشغيل الخطة كاملة');
  String get runOverview => _('The whole run', 'التشغيل كله');
  String get backToRun => _('Back to the whole run', 'العودة إلى التشغيل كله');
  String get runBudgetTitle => _('Budget', 'الميزانية');
  String get reviewCapacityTitle => _('Your review today', 'مراجعتك اليوم');
  String get coordinatorTitle => _('Al-Munassiq', 'المنسِّق');
  String get wavesTitle => _('Waves', 'الموجات');
  String wavesProgress(int done, int n) => _('$done of $n bricks done', '$done من $n لبنات منجزة');
  String integrationTitle(String branch) => _('Into $branch', 'الدمج في $branch');
  String get failuresTitle => _('Failures and what was done', 'الإخفاقات وما فُعل بها');
  String get decisionsTitle => _('Judgement calls', 'قرارات التقدير');
  String get gitGraphTitle => _('Git graph', 'مخطط Git');
  String get gitGraphEmpty => _('Branches appear here once a brick commits.', 'تظهر الفروع هنا بعد أول إيداع للبنة.');
  String buildersAtOnce(int n) =>
      n == 1 ? _('1 builder at a time', 'بنّاء واحد في كل مرة') : _('$n builders at once', '$n بنّائين معًا');
  String builderLane(int n) => _('Lane $n', 'المسار $n');
  String get laneFree => _('free', 'شاغر');
  String get addedByCoordinator => _('Added by Al-Munassiq', 'أضافها المنسِّق');
  String get excludedTitle => _('Left out of the run', 'خارج التشغيل');
  String waveStatus(String st) => switch (st) {
    'active' => _('In progress', 'جارية'),
    'done' => _('Done', 'منجزة'),
    _ => _('Not started', 'لم تبدأ'),
  };
  String waveLabel(String id) => _('Wave $id', 'الموجة $id');
  String get integrationBrickTag => _('Integration brick', 'لبنة دمج');
  String get sentBackTag => _('Sent to the planner', 'أُعيدت إلى المخطِّط');
  String get conflictTag => _('Conflict', 'تعارض');
  String failuresCount(int n) => n == 1 ? _('1 failure', 'إخفاق واحد') : _('$n failures', '$n إخفاقات');
  String get noRunCap => _('No cap on this run', 'لا سقف لهذا التشغيل');
  String spentOfCap(String spent, String cap) => _('$spent of $cap spent', 'أُنفق $spent من $cap');
  String percent(int n) => isArabic ? '\u2066$n %\u2069' : '$n %';
  String budgetThresholds(int pause, String pauseUsd, int stop, String stopUsd) => _(
    'At $pause % ($pauseUsd) no new brick starts · at $stop % ($stopUsd) builders stop after their current step',
    'عند $pause % ($pauseUsd) لا تبدأ لبنة جديدة · عند $stop % ($stopUsd) يتوقف البنّاؤون بعد خطوتهم الحالية',
  );
  String budgetLive(String usd) => _('$usd by attempts still running', '$usd من محاولات ما زالت تعمل');
  String get budgetAcknowledged =>
      _('You continued past 80 %: it won\'t pause there again.', 'واصلتَ بعد 80 %: لن يتوقف عندها مجددًا.');
  String get cheapOnlyTag => _('Only cheap bricks continue', 'تستمر اللبنات الرخيصة فقط');
  String capRaised(String from, String to, String by) =>
      _('Cap raised from $from to $to by $by', 'رُفع السقف من $from إلى $to بواسطة $by');
  String get unpricedCapNote => _(
    'A model call had no known price: the cap can\'t count it.',
    'استدعاء نموذج بلا سعر معروف: لا يستطيع السقف احتسابه.',
  );
  String reviewedToday(int min) => _('$min min reviewed today', '$min د روجعت اليوم');
  String reviewUsedToday(int used, int perDay) =>
      _('$used of $perDay min used today', '$used من $perDay د استُخدمت اليوم');
  String reviewWaiting(int min) => _('$min min wait for you now', '$min د تنتظرك الآن');
  String get reviewHeld => _('Held back: their review wouldn\'t fit today', 'مؤجلة: لن تتسع مراجعتها اليوم');
  String coordinatorCalls(int n, String cost) => n == 1
      ? _('1 judgement call · $cost', 'قرار تقدير واحد · $cost')
      : _('$n judgement calls · $cost', '$n قرارات تقدير · $cost');
  String get noCoordinatorModel =>
      _('No coordinator model: code decides everything', 'لا نموذج للتنسيق: الشيفرة تقرر كل شيء');
  String get coordinatorLead => _(
    'Code queues, dispatches, merges and meters. A model is asked only for judgement calls.',
    'الشيفرة ترتّب وترسل وتدمج وتحسب. ولا يُسأل نموذج إلا في قرارات التقدير.',
  );
  String get budgetExhaustedTitle => _('The cap is spent', 'نفد السقف');
  String budgetPausedTitle(int pct) => _('$pct % of the cap is spent', 'أُنفق $pct % من السقف');
  String get budgetExhaustedLead => _(
    'Builders stopped after their current step; their checkpoints are kept and those attempts don\'t count. Nothing continues until you decide.',
    'توقف البنّاؤون بعد خطوتهم الحالية؛ حُفظت نقاط حفظهم ولا تُحسب تلك المحاولات. لا يستمر شيء حتى تقرر.',
  );
  String get budgetPausedLead => _(
    'Bricks already building go on. No new brick starts until you decide.',
    'اللبنات التي تُبنى الآن تستمر. ولا تبدأ لبنة جديدة حتى تقرر.',
  );
  String get newCapLabel => _('New cap in \$', 'السقف الجديد بالدولار');
  String capMustExceed(String spent) => _('The new cap must be above $spent', 'يجب أن يزيد السقف الجديد على $spent');
  String raiseCapAndContinue(String cap) => _('Raise the cap to $cap and continue', 'رفع السقف إلى $cap والمتابعة');
  String continueToCap(String cap) => _('Continue to the $cap cap', 'المتابعة حتى سقف $cap');
  String get continueCheapOnly => _('Continue only cheap bricks', 'متابعة اللبنات الرخيصة فقط');
  String get stopTheRun => _('Stop the run', 'إيقاف التشغيل');
  String pauseTitle(String reason) => switch (reason) {
    'provider' => _('Paused: the providers keep failing', 'متوقف مؤقتًا: المزوّدون يخفقون مرارًا'),
    _ => _('Paused by you', 'أوقفتَه مؤقتًا'),
  };
  String get pauseLead => _(
    'No new brick starts; bricks in flight finish their pulse.',
    'لا تبدأ لبنة جديدة؛ واللبنات الجارية تُكمل دورتها.',
  );
  String get resumedAfterRestart => _('Resumed after a restart', 'استُؤنف بعد إعادة تشغيل');
  String recoveredLead(int records, int cut, int merges) => _(
    'The engine was restarted and took the run over from its journal ($records records) and Git. $cut cut-off attempts start again from their last checkpoint; $merges merges were confirmed. Nothing finished is built again.',
    'أُعيد تشغيل المحرك فاستلم التشغيل من سجلّه ($records سجلًا) ومن Git. تبدأ $cut محاولات مقطوعة من آخر نقطة حفظ؛ وتأكد $merges دمجًا. لا يُعاد بناء شيء أُنجز.',
  );
  String recoveredAction(String action, String state, int attempt) => switch (action) {
    'integrate' => _('verified: goes straight to integration', 'متحقَّق منها: تذهب إلى الدمج مباشرة'),
    'merged' => _('its merge was found in Git', 'وُجد دمجها في Git'),
    _ => _(
      'was ${nodeStatus(state).toLowerCase()} in attempt $attempt: starts again from its checkpoint',
      'كانت «${nodeStatus(state)}» في المحاولة $attempt: تبدأ من نقطة حفظها',
    ),
  };
  String sentBackTitle(String brick) => _('$brick went back to the planner', 'أُعيدت $brick إلى المخطِّط');
  String plannerSendBackLead(String proposal) => _(
    'Its attempts kept failing verification, so Al-Mukhattit revised the plan as proposal $proposal. Nothing changes until you accept it, and the new revision needs G1 (and G2) again before a run builds it.',
    'ظلت محاولاتها تخفق في التحقق، فراجع المخطِّط الخطة في المقترح $proposal. لا يتغير شيء حتى تقبله، وتحتاج المراجعة الجديدة إلى G1 (وG2) مجددًا قبل أن يبنيها تشغيل.',
  );
  String get sendBackFailedLead => _(
    'Its attempts kept failing verification, and the planner couldn\'t propose a revision. Open the plan to change the brick yourself.',
    'ظلت محاولاتها تخفق في التحقق، ولم يستطع المخطِّط اقتراح مراجعة. افتح الخطة لتغيّر اللبنة بنفسك.',
  );
  String openProposalInPlan(String p) => _('Open $p in the plan', 'فتح $p في الخطة');
  String get integrationEmpty => _(
    'Bricks are merged here one at a time, in dependency order.',
    'تُدمج اللبنات هنا واحدة تلو أخرى، بترتيب الاعتماد.',
  );
  String integrationStep(String step) => switch (step) {
    'queued' => _('queued', 'في الطابور'),
    'merging' => _('merging', 'قيد الدمج'),
    'merged' => _('merged', 'دُمجت'),
    'already_merged' => _('already merged', 'مدموجة من قبل'),
    'conflict' => _('conflict', 'تعارض'),
    'rebase' => _('back to its builder to rebase and resolve', 'عادت إلى بنّائها لإعادة الأساس وحل التعارض'),
    'integration_brick' => _('an integration brick resolves it', 'تحلّه لبنة دمج'),
    _ => step,
  };
  String get mergeConflictsTitle => _('Conflicts', 'التعارضات');
  String get decidedByModel => _('Al-Munassiq\'s model decided', 'قرّره نموذج المنسِّق');
  String get decidedByCode => _('Code\'s rule', 'قاعدة الشيفرة');
  String get failuresEmpty => _('No failure so far.', 'لا إخفاق حتى الآن.');
  String failureKind(String k) => switch (k) {
    'transient' => _('passing error', 'خطأ عابر'),
    'provider' => _('provider failure', 'إخفاق المزوّد'),
    'verification' => _('failed verification', 'أخفق التحقق'),
    'limit' => _('limit reached', 'بلغ الحد'),
    'interrupted' => _('cut off', 'انقطع'),
    'budget' => _('budget', 'الميزانية'),
    _ => k,
  };
  String failureAction(String a) => switch (a) {
    'retry' => _('tried again on the same model', 'أُعيدت على النموذج نفسه'),
    'fallback' => _('moved to the fallback model', 'انتقلت إلى النموذج البديل'),
    'escalate' => _('moved one route up', 'صعدت مسارًا'),
    'blocked' => _('blocked', 'عُلّقت'),
    'send_back' => _('sent back to the planner', 'أُعيدت إلى المخطِّط'),
    'again' => _('another attempt', 'محاولة أخرى'),
    _ => a,
  };
  String get decisionsEmpty => _('No judgement call so far.', 'لا قرار تقدير حتى الآن.');
  String decisionQuestion(String q) => switch (q) {
    'conflict' => _('A merge conflict', 'تعارض دمج'),
    'escalate' => _('Escalate or try again', 'التصعيد أم المحاولة مجددًا'),
    'send_back' => _('Send back to the planner', 'الإعادة إلى المخطِّط'),
    _ => q,
  };
  String decisionChoice(String c) => _('→ $c', '← $c');
  String decisionOption(String o) => switch (o) {
    'rebase' => _('rebase and resolve', 'إعادة الأساس والحل'),
    'integration_brick' => _('an integration brick', 'لبنة دمج'),
    'escalate' => _('one route up', 'مسار أعلى'),
    'again' => _('one more attempt', 'محاولة أخرى'),
    'send_back' => _('send back', 'الإعادة'),
    _ => o,
  };
  String decisionOptions(String list) => _('Options: $list', 'الخيارات: $list');
  String get inTheRunTitle => _('In the run', 'في التشغيل');
  String get verifiedTag => _('Verified', 'متحقَّق منها');
  String integratesLead(String brick) => _(
    'Added by Al-Munassiq to resolve a conflict of $brick. Its touch set is exactly the conflicting files; a person reviews it.',
    'أضافها المنسِّق لحل تعارض في $brick. نطاق لمسها هو الملفات المتعارضة بالضبط؛ ويراجعها شخص.',
  );
  String rebaseLead(String onto) => _(
    'This attempt rebases onto the run branch at $onto and resolves the conflict in:',
    'تعيد هذه المحاولة الأساس إلى فرع التشغيل عند $onto وتحل التعارض في:',
  );
  String get modelsTried => _('Models tried', 'النماذج التي جُرّبت');
  String escalatedLead(String from, String to, int? after) => after == null
      ? _('Moved from route $from to $to', 'انتقلت من مسار $from إلى $to')
      : _(
          'Moved from route $from to $to after $after failed attempts',
          'انتقلت من مسار $from إلى $to بعد $after محاولات مخفقة',
        );
  String get runWholePlanTitle => _('Run the whole plan', 'تشغيل الخطة كاملة');
  String get runWholePlanLead => _(
    'Al-Munassiq runs every ready brick of the live plan in waves. Bricks that touch the same files never build at the same time; each is verified and merged into a run branch, never into yours.',
    'يشغّل المنسِّق كل لبنة جاهزة في الخطة الحية على موجات. لا تُبنى لبنتان تلمسان الملفات نفسها في وقت واحد؛ وتُفحص كلٌّ منها وتُدمج في فرع تشغيل، لا في فرعك.',
  );
  String get fewerBuilders => _('Fewer builders at once', 'بنّاؤون أقل معًا');
  String get moreBuilders => _('More builders at once', 'بنّاؤون أكثر معًا');
  String planBudgetLine(String estimate, String cap, String pause, String stop) => _(
    'Estimated $estimate of a $cap cap · pauses at $pause · stops at $stop',
    'التقدير $estimate من سقف $cap · يتوقف مؤقتًا عند $pause · يتوقف عند $stop',
  );
  String reviewPerDay(int min) => _('$min min of your review a day', '$min د من مراجعتك يوميًا');
  String get runWholePlan => _('Run the whole plan', 'تشغيل الخطة كاملة');
  String runPlanOn(int bricks, int waves, String branch) =>
      _('Run $bricks bricks in $waves waves on $branch', 'تشغيل $bricks لبنات في $waves موجات على $branch');
  String get runKeepsGoing => _(
    'The engine runs it: you can close this window and come back.',
    'المحرك يشغّله: يمكنك إغلاق هذه النافذة والعودة.',
  );
  String graphRunDetail(int merges, String head) => _('$merges merges · head $head', '$merges دمج · الرأس $head');
  String graphBrickDetail(int commits, String? merge) => merge == null
      ? _('$commits commits', '$commits إيداعات')
      : _('$commits commits · merged $merge', '$commits إيداعات · دُمجت $merge');
  String boardWaves(int at, int total, int done, int n) =>
      _('Wave $at of $total · $done of $n done', 'الموجة $at من $total · $done من $n منجزة');
  String boardWaiting(int n) => n == 1 ? _('1 waits for you', 'واحدة بانتظارك') : _('$n wait for you', '$n بانتظارك');
  String boardPaused(String reason) => switch (reason) {
    'budget_80' => _('Paused at 80 % of the cap', 'متوقف مؤقتًا عند 80 % من السقف'),
    'budget_100' => _('The cap is spent', 'نفد السقف'),
    'provider' => _('Paused: providers failing', 'متوقف مؤقتًا: المزوّدون يخفقون'),
    _ => _('Paused by you', 'أوقفتَه مؤقتًا'),
  };
  String get boardSentBack => _('Plan revised: needs G1', 'رُوجعت الخطة: تحتاج G1');

  // Delivery, review at scale and Reflection (M10)
  String get approveOutcome => _('Approve the outcome', 'اعتماد النتيجة');
  String get sendBackFollowUp => _('Send back for a follow-up', 'إعادتها لعمل متابعة');
  String approveAfterLead(String branch, String sha) => sha.isEmpty
      ? _(
          'It is merged into $branch. Bricks that depend on it wait for your approval, and the run can\'t be delivered before it.',
          'دُمجت في $branch. تنتظر اللبنات المعتمدة عليها اعتمادك، ولا يُسلَّم التشغيل قبله.',
        )
      : _(
          'It is merged into $branch as $sha. Bricks that depend on it wait for your approval, and the run can\'t be delivered before it.',
          'دُمجت في $branch بالإيداع $sha. تنتظر اللبنات المعتمدة عليها اعتمادك، ولا يُسلَّم التشغيل قبله.',
        );
  String get approveAfterSendBackLead => _(
    'Sending it back counts as an escape. The next attempt continues from the brick branch, so its diff is only the follow-up; it is verified, merged and waits for you again.',
    'تُحسب الإعادة تسرّبًا. تكمل المحاولة التالية من فرع اللبنة، فلا يحوي فرقها إلا المتابعة؛ ثم تُتحقق وتُدمج وتنتظرك من جديد.',
  );
  String get reviewMinutesField => _('Minutes this review took (optional)', 'دقائق هذه المراجعة (اختياري)');
  String get reviewMinutesHint => _(
    'Leave it empty and NASAQ counts from when you opened the review.',
    'اتركه فارغًا ويحسب نسق الدقائق من لحظة فتحك المراجعة.',
  );
  String get minutesRange => _('Between 1 and 600 minutes', 'بين 1 و600 دقيقة');
  String minutesShort(int n) => _('$n min', '$n د');
  String reviewTook(int minutes, String source) =>
      source.isEmpty ? minutesShort(minutes) : _('$minutes min ($source)', '$minutes د ($source)');
  String minutesSource(String src) => switch (src) {
    'reported' => _('as you said', 'كما ذكرت'),
    'measured' => _('measured', 'مقيسة'),
    'estimate' => _('the estimate', 'حسب التقدير'),
    _ => src,
  };
  String estimateMinutes(int n) => _('estimate $n min', 'التقدير $n د');
  String get notFitsToday => _('Doesn\'t fit today', 'لا تتسع اليوم');
  String mergedAs(String sha) => _('merged as $sha', 'دُمجت بالإيداع $sha');
  String alertDelivery(String run) => _('$run is done and waits for you to deliver it', 'اكتمل $run وينتظر أن تسلّمه');
  String get openDelivery => _('Open delivery', 'فتح التسليم');

  // The review queue
  String get reviewQueueTitle => _('Review queue', 'قائمة المراجعة');
  String get openReviewQueue => _('Open the review queue', 'فتح قائمة المراجعة');
  String get reviewQueueLead => _(
    'Bricks waiting for a person across runs, oldest first. Your review minutes count against today\'s allowance, and Al-Munassiq paces new bricks to fit it.',
    'اللبنات التي تنتظر شخصًا في كل التشغيلات، الأقدم أولًا. تُحسب دقائق مراجعتك من حصة اليوم، ويضبط المنسِّق بدء اللبنات الجديدة لتتسع لها.',
  );
  String minutesLeftToday(int n) => _('$n min left today', 'بقي $n د اليوم');
  String get capacityOver => _(
    'More waits for you than fits today: new bricks that need a review are held back.',
    'ما ينتظرك أكثر مما يتسع اليوم: تؤجَّل اللبنات الجديدة التي تحتاج مراجعة.',
  );
  String capacityDay(String day) => _('Counted for $day (UTC)', 'محسوبة ليوم $day (UTC)');
  String get capacityUnknown =>
      _('This engine doesn\'t count review minutes yet.', 'هذا المحرك لا يحسب دقائق المراجعة بعد.');
  String get noReviewTimeToday =>
      _('No review time today (minutes_per_day = 0)', 'لا وقت للمراجعة اليوم (minutes_per_day = 0)');
  String get selectReview => _('Select a brick to open its review.', 'اختر لبنة لتفتح مراجعتها.');
  String get decidedToday => _('Decided today', 'قرارات اليوم');
  String get noDecisionsToday => _('No review decided today yet.', 'لم تُحسم أي مراجعة اليوم بعد.');
  String reviewOpenedAt(String ago) =>
      _('You opened it $ago: its minutes count from then', 'فتحتها $ago: تُحسب دقائقها منذئذ');
  String get deliverableTitle => _('What it delivers', 'ما تسلّمه');
  String get acceptanceTitle => _('Acceptance', 'معايير القبول');
  String get openTheBrick => _('Open the brick', 'فتح اللبنة');
  String get theRunBranch => _('the run branch', 'فرع التشغيل');
  String reviewDecided(String status) => _('This gate is decided: $status.', 'حُسمت هذه البوابة: $status.');
  String get reviewerVerdictTitle => _('Al-Mudaqqiq\'s verdict', 'حكم المدقِّق');
  String waitedFor(String time) => _('waited $time', 'انتظرت $time');

  // G4 Delivery
  String get reportAndDelivery => _('Report and delivery', 'التقرير والتسليم');
  String deliveryTitle(String run) => _('Deliver $run', 'تسليم $run');
  String get g4Label => _('G4 Delivery', 'G4 التسليم');
  String deliveryStatus(String st) => switch (st) {
    'awaiting' => _('Waiting for you', 'بانتظارك'),
    'held' => _('Held', 'معلَّق'),
    'delivering' => _('Delivering', 'قيد التسليم'),
    'delivered' => _('Delivered', 'سُلِّم'),
    'conflict' => _('Conflict', 'تعارض'),
    'failed' => _('Failed', 'فشل'),
    _ => st,
  };
  String noDelivery(String status) => _(
    'The run ended ${runStatus(status).toLowerCase()}, so it has no delivery. Retry or skip its bricks first.',
    'انتهى التشغيل بحالة «${runStatus(status)}»، فلا تسليم له. أعد محاولة لبناته أو أخرجها أولًا.',
  );
  String get deliveryNotYet => _('Delivery opens once every brick is done.', 'يُفتح التسليم حين تُنجز كل اللبنات.');
  String get deliveryLead => _(
    'Every brick is done. NASAQ brings the run branch up to date with its target, runs the project checks, commits the run\'s records, then merges it or opens a pull request. It never merges a pull request.',
    'أُنجزت كل اللبنات. يحدّث نسق فرع التشغيل من هدفه، ويشغّل فحوص المشروع، ويودِع سجلات التشغيل، ثم يدمجه أو يفتح طلب دمج. ولا يدمج طلب الدمج أبدًا.',
  );
  String get heldLead => _('You held it. Decide when you are ready.', 'علّقتَه. قرّر حين تكون مستعدًا.');
  String get deliveryStepsTitle => _('Steps', 'الخطوات');
  String get deliveryOptionsTitle => _('How to deliver', 'طريقة التسليم');
  String deliveryMethod(String m) => switch (m) {
    'pr' => _('Open a pull request', 'فتح طلب دمج'),
    'merge' => _('Merge locally', 'الدمج محليًا'),
    _ => m,
  };
  String deliverAction(String m, String target) => switch (m) {
    'pr' => _('Open a pull request into $target', 'فتح طلب دمج إلى $target'),
    _ => _('Merge into $target here', 'الدمج في $target هنا'),
  };
  String get holdDelivery => _('Hold for now', 'التعليق الآن');
  String get recommendedTag => _('Recommended', 'موصى به');
  String get unavailableTag => _('Not available', 'غير متاح');
  String get noRemote => _('No GitHub remote', 'لا مستودع بعيد على GitHub');
  String ghState(String gh) => switch (gh) {
    'missing' => _('gh is not installed', 'gh غير مثبّت'),
    'signed_out' => _('gh is not signed in', 'gh غير مسجَّل الدخول'),
    'signed_in' => _('gh is signed in', 'gh مسجَّل الدخول'),
    _ => gh,
  };
  String get prTitleLabel => _('Pull request title (optional)', 'عنوان طلب الدمج (اختياري)');
  String prTitleHint(String run) => _('Empty: nasaq: <plan title> ($run)', 'فارغ: nasaq: <عنوان الخطة> ($run)');
  String get draftPr => _('Open it as a draft', 'فتحه مسودة');
  String get autoDeliveryTitle => _('Auto-delivery', 'التسليم التلقائي');
  String autoDeliveryState(bool enabled, bool eligible) => !enabled
      ? _('off', 'متوقف')
      : eligible
      ? _('on: this run qualifies', 'يعمل: هذا التشغيل مؤهل')
      : _('on, but this run waits for you', 'يعمل، لكن هذا التشغيل ينتظرك');
  String deliveredAutomatically(String ago) => ago.isEmpty
      ? _('Decided by auto-delivery ([delivery] auto)', 'قرّره التسليم التلقائي ([delivery] auto)')
      : _('Decided by auto-delivery ([delivery] auto) $ago', 'قرّره التسليم التلقائي ([delivery] auto) $ago');
  String get deliveryCommentLabel => _('Note on this decision (optional)', 'ملاحظة على هذا القرار (اختيارية)');
  String get deliveryCommentHint =>
      _('Saved with the delivery, for whoever reads it later', 'تُحفظ مع التسليم لمن يقرؤه لاحقًا');
  String get decideAgainLead => _(
    'Deciding again starts over from the sync. The title, draft and note come from this decision.',
    'القرار من جديد يبدأ من المزامنة. العنوان والمسودة والملاحظة تُؤخذ من هذا القرار.',
  );
  String deliveryDecidedBy(String by, String ago) =>
      ago.isEmpty ? _('Decided by $by', 'قرّره $by') : _('Decided by $by $ago', 'قرّره $by $ago');
  String deliveryConflictLead(String branch, String target) => _(
    '$target moved, and these files conflict with $branch. Nothing else changed: resolve them on $branch, then decide again.',
    'تغيّر $target، وتتعارض هذه الملفات مع $branch. لم يتغير شيء آخر: حُلّها على $branch ثم قرّر من جديد.',
  );
  String get deliveryFailedLead => _('Nothing was delivered.', 'لم يُسلَّم شيء.');
  String deliveryFailedWith(String error) => _('Nothing was delivered: $error', 'لم يُسلَّم شيء: $error');
  String deliveryStep(String st) => switch (st) {
    'sync' => _('Bring up to date', 'التحديث من الهدف'),
    'checks' => _('Project checks', 'فحوص المشروع'),
    'records' => _('Commit the records', 'إيداع السجلات'),
    'merge' => _('Merge', 'الدمج'),
    'push' => _('Push', 'الدفع'),
    'pr' => _('Open the pull request', 'فتح طلب الدمج'),
    'prune' => _('Clean up', 'التنظيف'),
    _ => st,
  };
  String deliveredPr(int? number, bool draft) {
    final n = number == null ? '' : ' #$number';
    return draft
        ? _('Draft pull request$n opened', 'فُتح طلب دمج مسودة$n')
        : _('Pull request$n opened', 'فُتح طلب الدمج$n');
  }

  String get openPr => _('Open the pull request', 'فتح طلب الدمج');
  String get copyLink => _('Copy the link', 'نسخ الرابط');
  String get linkCopied => _('Link copied', 'نُسخ الرابط');
  String prKeepsBranch(String branch) => _('$branch stays for the pull request.', 'يبقى $branch من أجل طلب الدمج.');
  String get neverMergesPr => _(
    'NASAQ doesn\'t merge or approve the pull request, or change branch protection.',
    'لا يدمج نسق طلب الدمج ولا يعتمده، ولا يغيّر حماية الفروع.',
  );
  String deliveredMerge(String target) => _('Merged into $target', 'دُمج في $target');
  String get runBranchGone =>
      _('The run branch was deleted: its work is in the target.', 'حُذف فرع التشغيل: عمله في الهدف الآن.');
  String get recordsCommitted => _('Records committed', 'أُودعت السجلات');
  String prunedLine(int worktrees, int branches) => _(
    '$worktrees worktrees removed · $branches brick branches deleted',
    'أُزيلت $worktrees نسخ عمل · حُذفت $branches فروع لبنات',
  );
  String get keptLabel => _('Kept', 'بقي');

  // The run report
  String get openRunReport => _('Open the report', 'فتح التقرير');
  String get runReportTitle => _('Run report', 'تقرير التشغيل');
  String get metricsTitle => _('Metrics', 'المقاييس');
  String get reportLoading => _('Reading the report…', 'قراءة التقرير…');
  String get reportNotYet => _('The report is written when the run ends.', 'يُكتب التقرير حين ينتهي التشغيل.');
  String get perBrickTitle => _('Per brick', 'لكل لبنة');
  String get brickInReport => _('In the run report', 'في تقرير التشغيل');
  String get showReportMd => _('Show report.md', 'عرض report.md');
  String get hideReportMd => _('Hide report.md', 'إخفاء report.md');
  String get reportIsPrBody => _(
    'The same report is the pull request\'s body: no secrets and no local paths.',
    'هذا التقرير نفسه هو نص طلب الدمج: بلا أسرار ولا مسارات محلية.',
  );
  String get firstPassYield => _('First-pass yield', 'النجاح من أول مرة');
  String get costVsEstimate => _('Cost vs estimate', 'التكلفة مقابل التقدير');
  String get reviewVsEstimate => _('Review vs estimate', 'المراجعة مقابل التقدير');
  String get escapeRate => _('Escape rate', 'نسبة التسرّب');
  String get touchSetViolations => _('Touch-set violations', 'تجاوزات نطاق التعديل');
  String estimateOf(String v) => _('estimate $v', 'التقدير $v');
  String costOfEstimate(String cost, String estimate) => _('$cost of $estimate estimated', '$cost من تقدير $estimate');
  String bricksEnded(int done, int total, int blocked, int skipped) => [
    _('$done of $total done', '$done من $total منجزة'),
    if (blocked > 0) _('$blocked blocked', '$blocked معلّقة'),
    if (skipped > 0) _('$skipped skipped', '$skipped تُخطّيت'),
  ].join(' · ');
  String attemptsForBricks(int n) => n == 1 ? _('for 1 brick', 'للبنة واحدة') : _('for $n bricks', 'لـ $n لبنات');
  String escapedCount(int n) => n == 1 ? _('1 defect escaped', 'تسرّب عيب واحد') : _('$n escaped', 'تسرّب $n');
  String waitedForPeople(String time) => _('$time waiting for people', '$time في انتظار الأشخاص');
  String runCostSplit(String builder, String verifier, String coordinator, String planner) => _(
    'Builders $builder · reviewers $verifier · coordinator $coordinator · planner $planner',
    'البنّاؤون $builder · المراجعون $verifier · المنسِّق $coordinator · المخطِّط $planner',
  );
  String brickAttempts(int n) => n == 1 ? _('1 attempt', 'محاولة واحدة') : _('$n attempts', '$n محاولات');
  String turnsOfEstimate(int turns, int? estimate) => estimate == null
      ? _('$turns turns', '$turns دورات')
      : _('$turns of $estimate turns', '$turns من $estimate دورات');
  String reviewOfEstimate(int min, int? estimate) => estimate == null
      ? _('$min min review', '$min د مراجعة')
      : _('$min of $estimate min review', '$min من $estimate د مراجعة');
  String violationsCount(int n) =>
      n == 1 ? _('1 touch-set violation', 'تجاوز واحد للنطاق') : _('$n touch-set violations', '$n تجاوزات للنطاق');
  String get firstPassTag => _('First pass', 'من أول مرة');
  String reworkedTimes(int n) => _('Reworked $n×', 'أُعيدت $n مرة');
  String get escapedTag => _('Escaped', 'تسرّبت');
  String get escalatedTag => _('Moved up a route', 'رُفعت مسارًا');
  String get unpricedTag => _('Unpriced', 'بلا سعر');
  String get failedOnLabel => _('Failed on', 'أخفقت على');

  // ---- Hardening (M11): the container tier, runs across days, notifications, guard, costs ----

  // The container tier
  String get isolationTitle => _('Where it runs', 'أين تعمل');
  String get isolationNotYet => _('Shows once an attempt starts.', 'يظهر عند بدء محاولة.');
  String tierWhere(String tier) => switch (tier) {
    'container' => _("In the project's container", 'في حاوية المشروع'),
    'host' => _('On this computer (host)', 'على هذا الحاسوب (المضيف)'),
    _ => tier,
  };
  String tierTag(String tier) => switch (tier) {
    'container' => _('Container', 'حاوية'),
    'host' => _('Host', 'المضيف'),
    _ => tier,
  };
  String get hostFallbackTag => _('Host fallback', 'بديل المضيف');
  String tierWanted(String tier) => _('The project asks for: ${tierTag(tier)}', 'يطلب المشروع: ${tierTag(tier)}');
  String get containerEngineLabel => _('Runtime', 'محرّك الحاويات');
  String get containerImageLabel => _('Image', 'الصورة');
  String get containerWorkspaceLabel => _('Project folder inside', 'مجلد المشروع داخلها');
  String get egressLabel => _('Network', 'الشبكة');
  String egressValue(String applied) => switch (applied) {
    'none' => _('Off: no network', 'مقطوعة: بلا شبكة'),
    'open' => _('Open', 'مفتوحة'),
    'allow' => _('Only the listed hosts', 'المضيفات المدرجة فقط'),
    _ => applied,
  };
  String egressAsked(String wanted) => _('asked for: ${egressValue(wanted)}', 'المطلوب: ${egressValue(wanted)}');
  String get egressAllowLabel => _('Allowed hosts', 'المضيفات المسموح بها');
  String get secretsLabel => _('Secrets passed in (names only)', 'الأسرار الممرَّرة (الأسماء فقط)');
  String get noSecretsPassed => _('None', 'لا شيء');
  String get fallbackTitle =>
      _('This attempt runs on your computer, not in the container', 'تعمل هذه المحاولة على حاسوبك، لا في الحاوية');
  String get fallbackLead => _(
    "Its commands aren't kept to the brick's folder, and the network isn't limited. On Windows a script that deletes files outside the workspace isn't stopped (A40): start Docker or Podman, or use ask mode for repositories you don't trust.",
    'لا تُحصر أوامرها في مجلد اللبنة، ولا تُقيَّد الشبكة. وعلى Windows لا يُوقَف نصٌّ برمجي يحذف ملفات خارج مساحة العمل (A40): شغّل Docker أو Podman، أو استخدم وضع السؤال للمستودعات التي لا تثق بها.',
  );
  String fallbackWhy(String why) => _('Why: $why', 'السبب: $why');

  // Runs across days
  String get runNextDay => _('Goes on tomorrow', 'يكمل غدًا');
  String cycleDay(int days, String day) =>
      day.isEmpty ? _('Day $days', 'اليوم $days') : _('Day $days · $day UTC', 'اليوم $days · $day UTC');
  String daysSoFar(int n) => n == 1 ? _('1 day so far', 'يوم واحد حتى الآن') : _('$n days so far', '$n أيام حتى الآن');
  String get nextDayTitle =>
      _("Today's review minutes are used: the run goes on tomorrow", 'نفدت دقائق المراجعة اليوم: يكمل التشغيل غدًا');
  String get nextDayLead => _(
    'Nothing else can start, and the bricks below wait only for review time. NASAQ resumes the run by itself when the next UTC day starts; nobody has to restart it. A gate you decide now still counts at once.',
    'لا شيء آخر يمكن أن يبدأ، واللبنات أدناه تنتظر وقت المراجعة فقط. يستأنف نسق التشغيل وحده عند بدء اليوم التالي بتوقيت UTC، ولا يلزم أحدًا أن يعيد تشغيله. والبوابة التي تقررها الآن تُحتسب فورًا.',
  );
  String resumesAt(String utc, String local) =>
      _('Resumes at $utc UTC ($local your time)', 'يُستأنف عند $utc UTC (الساعة $local بتوقيتك)');
  String get heldForReviewTime => _('Waiting for review time', 'تنتظر وقت المراجعة');
  String queueNextDay(String run, String utc) => _(
    '$run goes on tomorrow ($utc UTC): what it builds next waits for review time.',
    'يكمل $run غدًا ($utc UTC): ما سيبنيه بعدُ ينتظر وقت المراجعة.',
  );

  // Notifications
  String get notificationsTitle => _('Notifications', 'الإشعارات');
  String notificationsTooltip(int unread) => unread == 0
      ? _('Notifications', 'الإشعارات')
      : unread == 1
      ? _('1 unread notification', 'إشعار واحد غير مقروء')
      : _('$unread unread notifications', '$unread إشعارات غير مقروءة');
  String get noNotifications =>
      _('Nothing needs you yet. When a run needs you, it shows here.', 'لا شيء ينتظرك بعد. حين يحتاجك تشغيل يظهر هنا.');
  String get markAllRead => _('Mark all as read', 'تعليم الكل كمقروء');
  String get clearNotifications => _('Clear the list', 'مسح القائمة');
  String get notificationSettings => _('Notification settings', 'إعدادات الإشعارات');
  String noticeKind(String kind) => switch (kind) {
    'gate' => _('Gate', 'بوابة'),
    'review' => _('Review', 'مراجعة'),
    'approval' => _('Approval', 'موافقة'),
    'budget' => _('Budget', 'الميزانية'),
    'blocked' => _('Blocked', 'معلّقة'),
    'paused' => _('Paused', 'موقوف مؤقتًا'),
    'review_day' => _('Review time', 'وقت المراجعة'),
    'delivery' => _('Delivery', 'التسليم'),
    'finished' => _('Finished', 'اكتمل'),
    'failed' => _('Ended early', 'انتهى مبكرًا'),
    _ => kind,
  };
  String noticeKindLead(String kind) => switch (kind) {
    'gate' => _(
      'An approval gate opens, before a build or after a merge',
      'تُفتح بوابة موافقة، قبل البناء أو بعد الدمج',
    ),
    'review' => _('A brick waits for your review', 'لبنة تنتظر مراجعتك'),
    'approval' => _('A builder asks before an action', 'بنّاء يستأذن قبل إجراء'),
    'budget' => _('The run reaches 80 % or 100 % of its budget', 'يبلغ التشغيل 80 % أو 100 % من ميزانيته'),
    'blocked' => _('A brick is blocked', 'لبنة معلّقة'),
    'paused' => _(
      'NASAQ paused the run (repeated provider outages)',
      'أوقف نسق التشغيل مؤقتًا (انقطاعات متكررة للمزوّد)',
    ),
    'review_day' => _("Today's review minutes are used", 'نفدت دقائق المراجعة اليوم'),
    'delivery' => _('The run is ready to deliver', 'التشغيل جاهز للتسليم'),
    'finished' => _('The run is done', 'اكتمل التشغيل'),
    'failed' => _('The run or its delivery ends without finishing', 'ينتهي التشغيل أو تسليمه دون اكتمال'),
    _ => kind,
  };
  String noticeHeadline(String kind, String run, String? brick) => switch ((kind, brick)) {
    ('gate', final b?) => _('$b waits at a gate in $run', 'تنتظر $b عند بوابة في $run'),
    ('review', final b?) => _('$b waits for your review', 'تنتظر $b مراجعتك'),
    ('review', null) => _('$run has a review waiting', 'في $run مراجعة تنتظرك'),
    ('approval', final b?) => _('The builder of $b asks before an action', 'يستأذن بنّاء $b قبل إجراء'),
    ('budget', _) => _('$run reached a budget threshold', 'بلغ $run حدًّا من ميزانيته'),
    ('blocked', final b?) => _('$b is blocked in $run', '$b معلّقة في $run'),
    ('paused', _) => _('$run is paused', 'أُوقف $run مؤقتًا'),
    ('review_day', _) => _('$run goes on tomorrow', 'يكمل $run غدًا'),
    ('delivery', _) => _('$run is ready to deliver', '$run جاهز للتسليم'),
    ('finished', _) => _('$run is done', 'اكتمل $run'),
    ('failed', _) => _('$run ended without finishing', 'انتهى $run دون اكتمال'),
    _ => run.isEmpty ? noticeKind(kind) : '$run · ${noticeKind(kind)}',
  };
  String deliveryNoticeFailed(String run) => _('The delivery of $run did not go through', 'لم يكتمل تسليم $run');
  String noticeOs(String os) => switch (os) {
    'shown' => _('Shown on your desktop', 'ظهر على سطح المكتب'),
    'off' => _('Not shown on your desktop: off for this kind', 'لم يظهر على سطح المكتب: مطفأ لهذا النوع'),
    'unavailable' => _(
      "This computer can't show desktop notifications",
      'لا يستطيع هذا الحاسوب إظهار إشعارات سطح المكتب',
    ),
    _ => '',
  };
  // The sound setting
  String get settingSound => _('Sounds', 'الأصوات');
  String get settingSoundLead => _(
    'A short sound when you send, when a long reply or a run finishes, and when something needs you. `NASAQ_SOUND=off` in an engine\'s environment turns them off for that engine.',
    'صوت قصير حين ترسل، وحين ينتهي رد طويل أو تشغيل، وحين يحتاجك شيء. و`NASAQ_SOUND=off` في بيئة محرك يطفئها لذلك المحرك.',
  );
  String soundValue(String? v) => v == 'off' ? _('Off', 'مطفأة') : _('On', 'مفعّلة');

  // The notify setting
  String get settingNotify => _('Desktop notifications', 'إشعارات سطح المكتب');
  String get settingNotifyLead => _(
    'When a run needs you, NASAQ asks Windows or your Linux desktop to show a notification. The list under the bell shows every notice either way.',
    'حين يحتاجك تشغيل يطلب نسق من Windows أو من سطح مكتب Linux إظهار إشعار. وقائمة الجرس تعرض كل تنبيه في الحالتين.',
  );
  String notifyValue(String? v) {
    if (v == null || v.isEmpty || v == 'on') return _('On, every kind', 'مفعّلة، لكل الأنواع');
    if (v == 'off') return _('Off', 'مطفأة');
    final kinds = [
      for (final k in v.split(','))
        if (k.trim().isNotEmpty) noticeKind(k.trim()),
    ];
    return _('Only: ${kinds.join(', ')}', 'فقط: ${kinds.join('، ')}');
  }

  String get notifyEvery => _('Every kind', 'كل الأنواع');
  String get notifyOff => _('Off', 'مطفأة');
  String get notifyOnly => _('Only these kinds', 'هذه الأنواع فقط');
  String get notifyPickOne => _('Pick at least one kind, or turn them off.', 'اختر نوعًا واحدًا على الأقل، أو أطفئها.');
  String get saveNotify => _('Save notifications', 'حفظ الإشعارات');

  /// What the engine said of this computer's OS notifications, or null when it can show them.
  String? notifyOsNote(String? os, String? reason) => switch (os) {
    'unavailable' when reason != null && reason.isNotEmpty => _(
      "This computer can't show desktop notifications ($reason); notices still appear in the app.",
      'لا يستطيع هذا الحاسوب إظهار إشعارات سطح المكتب ($reason)؛ وتظهر التنبيهات في التطبيق.',
    ),
    'unavailable' => _(
      "This computer can't show desktop notifications; notices still appear in the app.",
      'لا يستطيع هذا الحاسوب إظهار إشعارات سطح المكتب؛ وتظهر التنبيهات في التطبيق.',
    ),
    'off' => _(
      'The engine runs with `NASAQ_NOTIFY=off`: no desktop notifications, whatever is set here.',
      'يعمل المحرك مع `NASAQ_NOTIFY=off`: لا إشعارات على سطح المكتب أيًّا كان الإعداد هنا.',
    ),
    _ => null,
  };
  String get notifyEnvNote => _(
    '`NASAQ_NOTIFY=off` in an engine\'s environment turns them off for that engine.',
    '`NASAQ_NOTIFY=off` في بيئة محرك يطفئها لذلك المحرك.',
  );

  // The guard and compaction
  String guardKind(String g) => switch (g) {
    'denied' => _('Denied by a rule', 'رفضته قاعدة'),
    'refused' => _('Refused', 'رُفض'),
    'approved' => _('You allowed it', 'سمحتَ به'),
    'declined' => _('You declined it', 'رفضتَه'),
    'injection' => _('Instructions in the output, kept as data', 'تعليمات في المخرجات، عوملت كبيانات'),
    'redacted' => _('A secret was hidden from the model', 'أُخفي سرٌّ عن النموذج'),
    _ => g,
  };
  String get compactedStep =>
      _('Older tool output was cut to stay within the context', 'قُصّت مخرجات أدوات قديمة للبقاء ضمن السياق');
  String approvalDecided(String decision) => switch (decision) {
    'once' => _('Allowed once', 'سُمح به مرة'),
    'always' => _('Allowed from now on', 'سُمح به من الآن'),
    'deny' => _('Denied', 'رُفض'),
    _ => decision,
  };
  String get guardTitle => _('What the guard did', 'ما فعله الحارس');
  String guardCount(int n) => n == 1 ? _('1 record', 'سجل واحد') : _('$n records', '$n سجلات');

  // Costs
  String get costsTitle => _('Costs', 'التكاليف');
  String get perDoneBrick => _('Per done brick', 'لكل لبنة منجزة');
  String perDoneDetail(int done) => done == 1
      ? _('1 done, failed attempts included', 'لبنة منجزة واحدة، والمحاولات الفاشلة محسوبة')
      : _('$done done, failed attempts included', '$done منجزة، والمحاولات الفاشلة محسوبة');
  String get noneDoneYet => _('No brick is done yet', 'لا لبنة منجزة بعد');
  String get cacheHit => _('Cache hit', 'إصابات الذاكرة المؤقتة');
  String cacheDetail(int read, int input) =>
      _('$read of $input input tokens from the cache', '$read من $input رمز إدخال من الذاكرة المؤقتة');
  String get cacheUnknown => _('No provider reported cache use', 'لم يُبلغ أي مزوّد عن استخدام الذاكرة المؤقتة');
  String get doneBricksCost => _('Done bricks', 'اللبنات المنجزة');
  String ofRunTotal(String total) => _('of $total for the run', 'من $total للتشغيل');
  String perDoneShort(String v) => _('$v per done brick', '$v لكل لبنة منجزة');
  String cacheShort(String pct) => _('cache $pct', 'الذاكرة المؤقتة $pct');
  String cacheOfInput(String pct) => _('Cache: $pct of input', 'الذاكرة المؤقتة: $pct من الإدخال');
}
