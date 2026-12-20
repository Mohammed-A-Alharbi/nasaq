import 'package:flutter/material.dart';

import 'app.dart';
import 'state/settings.dart';

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  final settings = await AppSettings.load();
  runApp(NasaqApp(settings: settings));
}
