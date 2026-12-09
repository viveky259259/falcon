import 'package:flutter/material.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:falcon_calc/main.dart';
import '_h.dart';


void main() {
  testWidgets('5 M+ MC MR', (t) async {
    expect(await run(t, ['btn_5', 'btn_mplus', 'btn_mc', 'btn_clear', 'btn_mr']), '0');
  });
}
