import 'package:flutter/material.dart';
import 'package:re_highlight/languages/bash.dart';
import 'package:re_highlight/languages/c.dart';
import 'package:re_highlight/languages/cpp.dart';
import 'package:re_highlight/languages/csharp.dart';
import 'package:re_highlight/languages/css.dart';
import 'package:re_highlight/languages/dart.dart';
import 'package:re_highlight/languages/diff.dart';
import 'package:re_highlight/languages/dockerfile.dart';
import 'package:re_highlight/languages/go.dart';
import 'package:re_highlight/languages/ini.dart';
import 'package:re_highlight/languages/java.dart';
import 'package:re_highlight/languages/javascript.dart';
import 'package:re_highlight/languages/json.dart';
import 'package:re_highlight/languages/kotlin.dart';
import 'package:re_highlight/languages/makefile.dart';
import 'package:re_highlight/languages/markdown.dart';
import 'package:re_highlight/languages/powershell.dart';
import 'package:re_highlight/languages/python.dart';
import 'package:re_highlight/languages/ruby.dart';
import 'package:re_highlight/languages/rust.dart';
import 'package:re_highlight/languages/scss.dart';
import 'package:re_highlight/languages/shell.dart';
import 'package:re_highlight/languages/sql.dart';
import 'package:re_highlight/languages/swift.dart';
import 'package:re_highlight/languages/typescript.dart';
import 'package:re_highlight/languages/xml.dart';
import 'package:re_highlight/languages/yaml.dart';
import 'package:re_highlight/re_highlight.dart';

import '../../brand/nasaq_theme.dart';

/// The highlighter's grammar for an engine `language` (or a code fence's), or null for plain text.
String? grammarFor(String language) {
  final l = language.toLowerCase().trim();
  return switch (l) {
    'rust' || 'rs' => 'rust',
    'dart' => 'dart',
    'python' || 'py' => 'python',
    'javascript' || 'js' || 'jsx' || 'mjs' || 'cjs' => 'javascript',
    'typescript' || 'ts' || 'tsx' => 'typescript',
    'json' || 'jsonc' || 'json5' => 'json',
    'toml' || 'ini' || 'cfg' => 'ini',
    'yaml' || 'yml' => 'yaml',
    'markdown' || 'md' => 'markdown',
    'html' || 'htm' || 'xml' || 'svg' || 'plist' => 'xml',
    'css' => 'css',
    'scss' || 'sass' => 'scss',
    'sql' => 'sql',
    'bash' || 'sh' || 'zsh' => 'bash',
    'shell' || 'console' => 'shell',
    'powershell' || 'ps1' || 'pwsh' => 'powershell',
    'c' || 'h' => 'c',
    'cpp' || 'c++' || 'cc' || 'hpp' => 'cpp',
    'csharp' || 'cs' || 'c#' => 'csharp',
    'go' => 'go',
    'java' => 'java',
    'kotlin' || 'kt' => 'kotlin',
    'swift' => 'swift',
    'ruby' || 'rb' => 'ruby',
    'dockerfile' || 'docker' => 'dockerfile',
    'makefile' || 'make' => 'makefile',
    'diff' || 'patch' => 'diff',
    _ => null,
  };
}

/// The engine says `text` for files it has no language for; a few names still have one.
String languageFromName(String name, String language) {
  if (language != 'text') return language;
  final n = name.toLowerCase();
  if (n == 'makefile') return 'makefile';
  if (n.endsWith('.lock') || n == '.gitignore' || n == '.gitattributes') return 'text';
  if (n.endsWith('.rb')) return 'ruby';
  if (n.endsWith('.cs')) return 'csharp';
  if (n.endsWith('.scss')) return 'scss';
  if (n.endsWith('.diff') || n.endsWith('.patch')) return 'diff';
  if (n.endsWith('.ini') || n.endsWith('.cfg') || n.endsWith('.conf')) return 'ini';
  if (n.endsWith('.csv')) return 'csv';
  if (n.endsWith('.tsv')) return 'tsv';
  return language;
}

Highlight? _hl;

Highlight get _highlighter => _hl ??= Highlight()
  ..registerLanguages({
    'rust': langRust,
    'dart': langDart,
    'python': langPython,
    'javascript': langJavascript,
    'typescript': langTypescript,
    'json': langJson,
    'ini': langIni,
    'yaml': langYaml,
    'markdown': langMarkdown,
    'xml': langXml,
    'css': langCss,
    'scss': langScss,
    'sql': langSql,
    'bash': langBash,
    'shell': langShell,
    'powershell': langPowershell,
    'c': langC,
    'cpp': langCpp,
    'csharp': langCsharp,
    'go': langGo,
    'java': langJava,
    'kotlin': langKotlin,
    'swift': langSwift,
    'ruby': langRuby,
    'dockerfile': langDockerfile,
    'makefile': langMakefile,
    'diff': langDiff,
  });

/// A run of text and the highlight scope it is in (null: plain).
typedef CodeSegment = ({String text, String? scope});

/// Collects the highlighter's output as segments, split into lines.
class _LineRenderer implements HighlightRenderer {
  final lines = <List<CodeSegment>>[[]];
  final _scopes = <String?>[];

  @override
  void addText(String text) {
    final scope = _scopes.lastWhere((s) => s != null, orElse: () => null);
    final parts = text.split('\n');
    for (var i = 0; i < parts.length; i++) {
      if (i > 0) lines.add([]);
      if (parts[i].isNotEmpty) lines.last.add((text: parts[i], scope: scope));
    }
  }

  @override
  void openNode(DataNode node) => _scopes.add(node.scope);

  @override
  void closeNode(DataNode node) {
    if (_scopes.isNotEmpty) _scopes.removeLast();
  }
}

/// [code] split into lines of highlighted segments; plain lines when the language has no grammar.
List<List<CodeSegment>> highlightLines(String code, String language) {
  final text = code.replaceAll('\r\n', '\n');
  final grammar = grammarFor(language);
  List<List<CodeSegment>> plain() => [
    for (final l in text.split('\n')) [if (l.isNotEmpty) (text: l, scope: null)],
  ];
  if (grammar == null) return plain();
  try {
    final r = _LineRenderer();
    _highlighter.highlight(code: text, language: grammar).render(r);
    return r.lines;
  } on Object {
    return plain();
  }
}

/// Highlight colours from the brand roles, so code reads well in Night and Day.
class CodePalette {
  CodePalette(this.t);
  final NasaqTokens t;

  /// The colour and weight for a highlight scope such as `keyword` or `title.function`.
  TextStyle? styleFor(String? scope) {
    if (scope == null) return null;
    final head = scope.split('.').first;
    return switch (head) {
      'keyword' || 'selector-tag' || 'doctag' => TextStyle(color: t.onPrimarySoft, fontWeight: FontWeight.w500),
      'built_in' || 'type' || 'class' => TextStyle(color: t.info),
      'title' || 'section' || 'name' || 'selector-id' => TextStyle(color: t.info, fontWeight: FontWeight.w500),
      'string' || 'regexp' || 'addition' || 'template-tag' => TextStyle(color: t.success),
      'number' || 'literal' || 'symbol' || 'bullet' => TextStyle(color: t.warning),
      'comment' || 'quote' => TextStyle(color: t.textSubtle, fontStyle: FontStyle.italic),
      'meta' || 'selector-pseudo' || 'selector-class' => TextStyle(color: t.textMuted),
      'attr' || 'attribute' || 'property' || 'variable' || 'template-variable' || 'params' => TextStyle(color: t.text),
      'tag' => TextStyle(color: t.onPrimarySoft),
      'deletion' => TextStyle(color: t.danger),
      'link' => TextStyle(color: t.info, decoration: TextDecoration.underline),
      'emphasis' => const TextStyle(fontStyle: FontStyle.italic),
      'strong' => const TextStyle(fontWeight: FontWeight.w600),
      _ => null,
    };
  }

  /// One line as a span over [base].
  TextSpan line(List<CodeSegment> segments, TextStyle base) => TextSpan(
    style: base,
    children: [for (final s in segments) TextSpan(text: s.text, style: styleFor(s.scope))],
  );
}
