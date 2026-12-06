import 'package:flutter_test/flutter_test.dart';
import '_helpers.dart';

void main() {
  testWidgets('± flips the sign', (t) async {
    expect(await press(t, ['btn_5', 'btn_sign']), '-5');
  });
  testWidgets('± twice restores it', (t) async {
    expect(await press(t, ['btn_5', 'btn_sign', 'btn_sign']), '5');
  });
  testWidgets('a negated number computes', (t) async {
    expect(await press(t, ['btn_3', 'btn_sign', 'btn_plus', 'btn_5', 'btn_equals']), '2');
  });
}
