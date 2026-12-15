type token = Number of string | Add | Sub | Mul | Div | Open | Close | Unknown

let ( let* ) = Result.bind

let tokenize text =
  let size = String.length text in
  let rec end_number pos =
    if pos = size then pos
    else match text.[pos] with
    | '0' .. '9' | '.' -> end_number (pos + 1)
    | _ -> pos
  in
  let rec scan pos =
    if pos = size then []
    else match text.[pos] with
    | ' ' | '\t' -> scan (pos + 1)
    | '+' -> Add :: scan (pos + 1)
    | '-' -> Sub :: scan (pos + 1)
    | '*' -> Mul :: scan (pos + 1)
    | '/' -> Div :: scan (pos + 1)
    | '(' -> Open :: scan (pos + 1)
    | ')' -> Close :: scan (pos + 1)
    | '0' .. '9' | '.' ->
        let stop = end_number pos in
        Number (String.sub text pos (stop - pos)) :: scan stop
    | _ -> Unknown :: scan (pos + 1)
  in
  scan 0

let priority = function
  | Add | Sub -> 1
  | Mul | Div -> 2
  | _ -> 0

let apply op left right =
  match op with
  | Add -> Ok (left +. right)
  | Sub -> Ok (left -. right)
  | Mul -> Ok (left *. right)
  | Div when right = 0.0 -> Error "ゼロで割れません"
  | Div -> Ok (left /. right)
  | _ -> Error "演算子が必要です"

let rec expression minimum tokens =
  let* left, rest = operand tokens in
  infix minimum left rest

and infix minimum left tokens =
  match tokens with
  | op :: rest when priority op >= minimum ->
      let* right, tail = expression (priority op + 1) rest in
      let* value = apply op left right in
      infix minimum value tail
  | _ -> Ok (left, tokens)

and operand = function
  | [] -> Error "数値または式が必要です"
  | Add :: rest -> operand rest
  | Sub :: rest ->
      let* value, tail = operand rest in
      Ok (-.value, tail)
  | Open :: rest ->
      let* value, tail = expression 1 rest in
      (match tail with
       | Close :: after -> Ok (value, after)
       | _ -> Error "閉じ括弧が必要です")
  | Number digits :: rest ->
      (match float_of_string_opt digits with
       | Some value when Float.is_finite value -> Ok (value, rest)
       | _ -> Error "数値が必要です")
  | _ -> Error "数値が必要です"

let char_count text =
  let rec count pos length =
    if pos = String.length text then length
    else
      let decoded = String.get_utf_8_uchar text pos in
      count (pos + Uchar.utf_decode_length decoded) (length + 1)
  in
  count 0 0

let calculate text =
  if char_count text > 100 then Error "式は100文字以内で入力してください"
  else
    let* value, rest = expression 1 (tokenize text) in
    match rest with
    | [] -> Ok value
    | _ -> Error "式の末尾に余分な文字があります"

let rec run () =
  match input_line stdin with
  | exception End_of_file -> ()
  | line ->
      let text = String.trim line in
      if text <> "quit" then (
        if text <> "" then (
          match calculate text with
          | Ok value -> print_endline (string_of_float value)
          | Error message -> prerr_endline ("エラー: " ^ message));
        run ())

let () = run ()
