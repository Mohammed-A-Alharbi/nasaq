import '../engine/protocol.dart';

/// One row of the conversation view.
sealed class ChatItem {}

/// What the owner asked.
final class UserItem extends ChatItem {
  UserItem(this.text);
  final String text;
}

/// Answer text; grows while the model streams.
final class AnswerItem extends ChatItem {
  AnswerItem([String text = '']) : buffer = StringBuffer(text);
  final StringBuffer buffer;
  String get text => buffer.toString();
}

/// A tool step: running until [ok] is set.
final class ToolItem extends ChatItem {
  ToolItem({required this.id, required this.tool, required this.subject, this.ok, this.output = ''});
  final String id, tool, subject;
  bool? ok;
  String output;
  bool get running => ok == null;
}

/// The agent's task list; one per request, updated in place.
final class TodosItem extends ChatItem {
  TodosItem(this.todos);
  List<Todo> todos;
}

/// An approval the engine is waiting for, or one that was answered.
final class ApprovalItem extends ChatItem {
  ApprovalItem({required this.id, required this.tool, required this.subject, required this.reason});
  final String id, tool, subject, reason;
  ApprovalDecision? decision;
  String? feedback;
  bool get pending => decision == null;
}

/// A rate-limit or network retry.
final class RetryItem extends ChatItem {
  RetryItem({required this.attempt, required this.waitSecs, required this.error});
  final int attempt, waitSecs;
  final String error;
}

/// How a request ended: "Worked 12s · ↑ 2.4k ↓ 180".
final class FooterItem extends ChatItem {
  FooterItem(this.finished);
  final RequestFinished finished;
}

/// An error the engine reported for a command.
final class NoticeItem extends ChatItem {
  NoticeItem(this.message);
  final String message;
}
