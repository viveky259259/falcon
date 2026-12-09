import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('5 00', (t) async {
    expect(await run(t, ['btn_5', 'btn_00']), '500');
  });
  testWidgets('00 on 0', (t) async {
    expect(await run(t, ['btn_00']), '0');
  });
}
