use reml_frontend::parser::ParserDriver;
use reml_frontend::typeck::{TypecheckConfig, TypecheckDriver};

fn typecheck(source: &str) -> Vec<String> {
    let parsed = ParserDriver::parse(source);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse diagnostics: {:?}",
        parsed.diagnostics
    );
    let module = parsed.value.expect("module");
    TypecheckDriver::infer_module(Some(&module), &TypecheckConfig::default())
        .violations
        .into_iter()
        .map(|violation| format!("{}:{}", violation.code, violation.message))
        .collect()
}

#[test]
fn eight_actor_apis_accept_canonical_signatures() {
    let violations = typecheck(
        r#"
use std.concurrency.actor as Actor
use std.time.duration as Duration

fn identity_int_codec() -> Codec<int, int> {
  "identity"
}

type StockRequest = GetStock(ReplyTo<int>) | Ignore

fn decode_reply(_quantity: int) -> Result<string, AsyncError> {
  Ok("在庫あり")
}

fn request(target: ActorRef<StockRequest>) {
  let _: Future<Result<int, AsyncError>> =
    Actor.ask(target, |reply_to| GetStock(reply_to), Duration.from_millis(5))
  let _: Future<Result<string, AsyncError>> =
    Actor.ask_with(target, |reply_to| GetStock(reply_to), decode_reply, Duration.from_millis(5))
}

fn channel() -> Result<(), AsyncError> {
  let (sender, receiver) =
    match Actor.create_channel(2, identity_int_codec()) with
      | Ok(endpoints) -> endpoints
      | Err(error) -> return Err(error)
  let _: Future<Result<(), AsyncError>> = Actor.send(sender, 11)
  let _: Future<Result<int, AsyncError>> = Actor.receive(receiver)
  Actor.close_channel(sender)
}

fn metrics(
  receiver: DslReceiver<int>,
  options: ChannelMetricOptions,
) -> Result<ChannelMetricsHandle, AsyncError> {
  Actor.channel_metrics(receiver, "actor.receiver", options)
}

fn system() -> ActorSystem {
  Actor.in_memory_system()
}
"#,
    );
    assert!(violations.is_empty(), "violations: {violations:?}");
}

#[test]
fn actor_send_rejects_a_mismatched_sender_message_type() {
    let violations = typecheck(
        r#"
use std.concurrency.actor as Actor

fn wrong(sender: DslSender<int>) {
  let _ = Actor.send(sender, "wrong")
}
"#,
    );
    assert!(!violations.is_empty());
}

#[test]
fn ask_with_preserves_the_decoder_reply_type() {
    let violations = typecheck(
        r#"
use std.concurrency.actor as Actor
use std.time.duration as Duration

fn decode_reply(message: int) -> Result<string, AsyncError> {
  Ok("reply")
}

type Request = Read(ReplyTo<int>) | Ignore

fn wrong(target: ActorRef<Request>) -> Future<Result<int, AsyncError>> {
  Actor.ask_with(target, |reply_to| Read(reply_to), decode_reply, Duration.from_millis(5))
}
"#,
    );
    assert!(!violations.is_empty());
}
