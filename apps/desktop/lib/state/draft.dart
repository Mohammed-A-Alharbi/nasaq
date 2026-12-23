import 'dart:io';
import 'dart:ui' as ui;

import 'package:flutter/foundation.dart';

/// Something attached to the next request.
sealed class DraftPart {
  const DraftPart();
}

/// A file on disk (dropped, pasted from a file manager, or picked).
final class FilePart extends DraftPart {
  const FilePart(this.path, {this.bytes});
  final String path;
  final int? bytes;
  String get name => path.split(RegExp(r'[\\/]')).where((p) => p.isNotEmpty).lastOrNull ?? path;
}

/// Content without a file, such as a pasted screenshot; saved into the project when sent.
final class BlobPart extends DraftPart {
  const BlobPart(this.name, this.data);
  final String name;
  final Uint8List data;
}

/// A long pasted text, shown as one chip and sent as part of the request text.
final class PastedText extends DraftPart {
  const PastedText(this.text);
  final String text;
  int get lines => '\n'.allMatches(text.trimRight()).length + 1;
}

/// The attachments of the request being written.
class Draft extends ChangeNotifier {
  /// Pasted text longer than this many lines, or characters, becomes a chip.
  static const longLines = 12;
  static const longChars = 2000;

  final parts = <DraftPart>[];
  int _pasted = 0;

  bool get isEmpty => parts.isEmpty;

  /// Whether [text] is long enough to paste as a chip instead of into the box.
  static bool isLong(String text) =>
      text.length > longChars || '\n'.allMatches(text.trimRight()).length + 1 > longLines;

  /// Adds files on disk; a `file://` URL (as some Linux file managers hand over) becomes its path.
  void addPaths(Iterable<String> paths) {
    for (final raw in paths) {
      final p = _fromUrl(raw);
      if (p.isEmpty || parts.any((x) => x is FilePart && x.path == p)) continue;
      int? size;
      try {
        size = File(p).lengthSync();
      } on FileSystemException {
        size = null;
      }
      parts.add(FilePart(p, bytes: size));
    }
    notifyListeners();
  }

  void addPasted(String text) {
    parts.add(PastedText(text));
    notifyListeners();
  }

  /// Adds a pasted image, as PNG unless it is already PNG, JPEG, GIF or WebP.
  Future<void> addImage(Uint8List data) async {
    final png = await toViewable(data);
    if (png == null) return;
    _pasted++;
    final ext = imageExtension(png) ?? 'png';
    parts.add(BlobPart('pasted-image-${_stamp()}-$_pasted.$ext', png));
    notifyListeners();
  }

  void remove(DraftPart p) {
    parts.remove(p);
    notifyListeners();
  }

  void clear() {
    parts.clear();
    notifyListeners();
  }

  /// The request text: what was typed, then each pasted text.
  String compose(String typed) => [
    typed.trim(),
    for (final p in parts.whereType<PastedText>()) p.text.trimRight(),
  ].where((s) => s.isNotEmpty).join('\n\n');

  List<String> get paths => [for (final p in parts.whereType<FilePart>()) p.path];

  Map<String, List<int>> get blobs => {for (final p in parts.whereType<BlobPart>()) p.name: p.data};

  static String _fromUrl(String p) {
    if (!p.toLowerCase().startsWith('file:')) return p;
    try {
      return Uri.parse(p).toFilePath(windows: Platform.isWindows);
    } on Object {
      return p;
    }
  }

  static String _stamp() {
    final n = DateTime.now();
    String two(int v) => v.toString().padLeft(2, '0');
    return '${n.year}${two(n.month)}${two(n.day)}-${two(n.hour)}${two(n.minute)}${two(n.second)}';
  }
}

/// `png`, `jpg`, `gif` or `webp` when [b] is one of those; null otherwise.
String? imageExtension(Uint8List b) {
  bool starts(List<int> sig, [int at = 0]) {
    if (b.length < at + sig.length) return false;
    for (var i = 0; i < sig.length; i++) {
      if (b[at + i] != sig[i]) return false;
    }
    return true;
  }

  if (starts([0x89, 0x50, 0x4E, 0x47])) return 'png';
  if (starts([0xFF, 0xD8, 0xFF])) return 'jpg';
  if (starts([0x47, 0x49, 0x46, 0x38])) return 'gif';
  if (starts([0x52, 0x49, 0x46, 0x46]) && starts([0x57, 0x45, 0x42, 0x50], 8)) return 'webp';
  return null;
}

/// [data] if a model can view it as is; otherwise (a Windows clipboard bitmap) re-encoded as PNG.
/// Null when it isn't an image Flutter can decode.
Future<Uint8List?> toViewable(Uint8List data) async {
  if (imageExtension(data) != null) return data;
  try {
    final codec = await ui.instantiateImageCodec(data);
    final frame = await codec.getNextFrame();
    final png = await frame.image.toByteData(format: ui.ImageByteFormat.png);
    frame.image.dispose();
    return png?.buffer.asUint8List();
  } on Object catch (e) {
    debugPrint('Pasted image not decoded: $e');
    return null;
  }
}

/// "12 KB", "3.4 MB".
String fileSize(int bytes) {
  if (bytes < 1024) return '$bytes B';
  if (bytes < 1024 * 1024) return '${(bytes / 1024).toStringAsFixed(0)} KB';
  return '${(bytes / (1024 * 1024)).toStringAsFixed(1)} MB';
}
