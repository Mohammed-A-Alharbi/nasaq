// The app plus debug service extensions, for scripted UI checks without a mouse:
//
//   flutter run -d windows -t tool/drive_main.dart
//   GET <vm-service-url>/ext.nasaq.tapText?text=Create%20project
//   GET <vm-service-url>/ext.nasaq.tap?x=100&y=200          (logical pixels)
//   GET <vm-service-url>/ext.nasaq.type?text=add%20a%20README (into the focused field)
//   GET <vm-service-url>/ext.nasaq.paste                      (Ctrl+V in the focused field)
//   GET <vm-service-url>/ext.nasaq.shot                       (PNG, base64, of what Flutter drew)
//
// Not part of the shipped app: `lib/main.dart` is the entry point for builds.

import 'dart:convert';
import 'dart:developer';

import 'dart:ui' as ui;

import 'package:flutter/gestures.dart';
import 'package:flutter/material.dart';
import 'package:flutter/rendering.dart';
import 'package:nasaq_desktop/main.dart' as app;

Future<void> main() async {
  _register('tap', (p) async {
    _tapAt(Offset(double.parse(p['x']!), double.parse(p['y']!)));
    return 'tapped';
  });
  _register('tapText', (p) async {
    final text = p['text']!;
    final index = int.tryParse(p['index'] ?? '') ?? 0;
    final hits = _findText(text);
    if (hits.length <= index) return 'not found: $text';
    final box = hits[index];
    _tapAt(box.localToGlobal(box.size.center(Offset.zero)));
    return 'tapped $text (${hits.length} matches)';
  });
  _register('type', (p) async {
    final ctx = FocusManager.instance.primaryFocus?.context;
    EditableTextState? state;
    ctx?.visitAncestorElements((e) {
      if (e is StatefulElement && e.state is EditableTextState) {
        state = e.state as EditableTextState;
        return false;
      }
      return true;
    });
    if (state == null && ctx is StatefulElement && ctx.state is EditableTextState) {
      state = ctx.state as EditableTextState;
    }
    if (state == null) return 'no focused text field';
    final v = state!.textEditingValue;
    final t = v.text + p['text']!;
    state!.userUpdateTextEditingValue(
      TextEditingValue(
        text: t,
        selection: TextSelection.collapsed(offset: t.length),
      ),
      SelectionChangedCause.keyboard,
    );
    return 'typed';
  });
  // Ctrl+V in the focused field, without OS key presses (those go to whichever window is in front).
  _register('paste', (p) async {
    final ctx = FocusManager.instance.primaryFocus?.context;
    if (ctx == null) return 'nothing focused';
    Actions.maybeInvoke(ctx, const PasteTextIntent(SelectionChangedCause.keyboard));
    await Future<void>.delayed(const Duration(milliseconds: 800));
    return 'pasted';
  });
  _register('shot', (p) async {
    final view = WidgetsBinding.instance.renderViews.first;
    final layer = view.debugLayer! as OffsetLayer;
    final image = await layer.toImage(Offset.zero & view.size, pixelRatio: view.flutterView.devicePixelRatio);
    final png = await image.toByteData(format: ui.ImageByteFormat.png);
    image.dispose();
    return base64Encode(png!.buffer.asUint8List());
  });
  await app.main();
}

void _register(String name, Future<String> Function(Map<String, String>) f) {
  registerExtension('ext.nasaq.$name', (method, params) async {
    try {
      final r = await f(params);
      await WidgetsBinding.instance.endOfFrame;
      return ServiceExtensionResponse.result(jsonEncode({'result': r}));
    } on Object catch (e) {
      return ServiceExtensionResponse.error(ServiceExtensionResponse.extensionError, '$e');
    }
  });
}

int _pointer = 100;

void _tapAt(Offset at) {
  final id = ++_pointer;
  final binding = GestureBinding.instance;
  binding.handlePointerEvent(PointerAddedEvent(pointer: id, position: at));
  binding.handlePointerEvent(PointerDownEvent(pointer: id, position: at));
  binding.handlePointerEvent(PointerUpEvent(pointer: id, position: at));
}

/// Render boxes of visible text equal to [text].
List<RenderBox> _findText(String text) {
  final out = <RenderBox>[];
  void visit(Element e) {
    final w = e.widget;
    final s = w is RichText ? w.text.toPlainText() : null;
    if (s == text) {
      final ro = e.findRenderObject();
      if (ro is RenderBox && ro.attached && ro.hasSize) out.add(ro);
    }
    e.visitChildren(visit);
  }

  WidgetsBinding.instance.rootElement?.visitChildren(visit);
  return out;
}
