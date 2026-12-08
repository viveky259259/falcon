import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('12+5 CE 3=', (t) async {
    expect(await run(t, ['btn_1', 'btn_2', 'btn_plus', 'btn_5', 'btn_ce', 'btn_3', 'btn_equals']), '15');
  });
}
