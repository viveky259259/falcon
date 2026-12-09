import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('20 ones', (t) async {
    expect(await run(t, ['btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1', 'btn_1']), '111111111111111');
  });
}
