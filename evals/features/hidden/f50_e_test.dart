import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('e', (t) async {
    expect(await run(t, ['btn_scientific', 'btn_e']), '2.7182818285');
  });
}
