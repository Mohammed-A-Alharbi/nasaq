import 'package:flutter/material.dart';

import 'app.dart';
import 'state/settings.dart';
import 'state/sounds.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final settings = await AppSettings.load();
  runApp(NasaqApp(settings: settings, sounds: Sounds()));
}
