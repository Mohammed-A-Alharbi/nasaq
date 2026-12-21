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
  String tryRole(String name) => _('Try $name', 'جرّب «$name»');
  String get tryRoleLead => _(
    'NASAQ sends the text to the role\'s model and checks the answer against the role\'s schema, retrying with the errors.',
    'يرسل نسق النص إلى نموذج الدور ويتحقق من الإجابة وفق مخطط الدور، ويعيد المحاولة مع الأخطاء.',
  );
  String get roleInputHint => _('Text for the role to read', 'نص ليقرأه الدور');
  String get runTestRole => _('Run test role', 'تشغيل الدور التجريبي');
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
  String get on => _('On', 'مفعّل');
  String get off => _('Off', 'متوقف');
}
