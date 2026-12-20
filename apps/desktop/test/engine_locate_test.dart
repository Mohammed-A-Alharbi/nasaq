import 'dart:io';

import 'package:flutter_test/flutter_test.dart';
import 'package:nasaq_desktop/engine/engine_process.dart';
import 'package:nasaq_desktop/engine/projects_cli.dart';

void main() {
  final name = Platform.isWindows ? 'nasaq.exe' : 'nasaq';
  bool none(String _) => false;

  test('the setting wins', () {
    expect(locateEngine(' /opt/nasaq ', env: {'NASAQ_BIN': '/x'}, exists: none), ('/opt/nasaq', EngineSource.setting));
  });

  test('then NASAQ_BIN', () {
    expect(locateEngine('', env: {'NASAQ_BIN': '/x/nasaq'}, exists: none), ('/x/nasaq', EngineSource.env));
  });

  test('then the binary next to the app', () {
    final (path, source) = locateEngine(null, env: {}, appDir: 'appdir', exists: (p) => p.endsWith(name));
    expect(source, EngineSource.bundled);
    expect(path, 'appdir${Platform.pathSeparator}$name');
  });

  test('then nasaq on PATH', () {
    expect(locateEngine(null, env: {}, appDir: 'appdir', exists: none), ('nasaq', EngineSource.path));
  });

  test('process errors lose the runtime source location', () {
    expect(
      cleanProcessError(
        'The system cannot find the file specified (at ../../../flutter/third_party/dart/runtime/bin/process_win.cc:579)',
      ),
      'The system cannot find the file specified',
    );
    expect(cleanProcessError('No such file or directory'), 'No such file or directory');
  });
}
