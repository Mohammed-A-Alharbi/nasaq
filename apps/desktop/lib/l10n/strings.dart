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
  String get showAll => _('Show all', 'عرض الكل');
  String get showLess => _('Show less', 'عرض أقل');

  // Sidebars
  String get collapseSidebar => _('Collapse sidebar', 'طي الشريط الجانبي');
  String get expandSidebar => _('Expand sidebar', 'توسيع الشريط الجانبي');
  String get resizeHint => _('Drag to resize · double-click to reset', 'اسحب لتغيير العرض · انقر مرتين للإعادة');
  String get recent => _('Recent', 'الأخيرة');

  // Rules
  String get rules => _('Rules', 'القواعد');
  String get rulesLead => _(
    'What NASAQ follows in this project: your instructions, the permission rules and the project file.',
    'ما يلتزم به نسق في هذا المشروع: تعليماتك وقواعد الأذونات وملف المشروع.',
  );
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
  String get scopeGlobal => _('All projects', 'كل المشاريع');
  String sourceLabel(String source) => switch (source) {
    'project' => scopeProject,
    'global' => scopeGlobal,
    'default' => _('Default', 'الافتراضي'),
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

  // Onboarding
  String get onboardTitle => _('Connect a model provider', 'اربط مزوّد نماذج');
  String get onboardLead => _(
    'NASAQ needs an API key to work. Paste one and NASAQ finds the provider, checks the key and lists its models.',
    'يحتاج نسق إلى مفتاح API ليعمل. الصقه وسيتعرّف نسق على المزوّد ويتحقق من المفتاح ويعرض نماذجه.',
  );
  String get pickModelTitle => _('Choose a model', 'اختر نموذجًا');
  String get pickModelLead => _('You can change it later in Settings.', 'يمكنك تغييره لاحقًا من الإعدادات.');
  String get keepDefaultModel => _('Keep the default model', 'إبقاء النموذج الافتراضي');
}
