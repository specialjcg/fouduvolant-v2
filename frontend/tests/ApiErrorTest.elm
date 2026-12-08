module ApiErrorTest exposing (suite)

import ApiError exposing (ApiError(..))
import Dict
import Expect
import Http
import Test exposing (Test, describe, test)


errorResponse : Int -> String -> Http.Response String
errorResponse status body =
    Http.BadStatus_
        { url = "/x", statusCode = status, statusText = "", headers = Dict.empty }
        body


ignoreBody : String -> Result String ()
ignoreBody _ =
    Ok ()


suite : Test
suite =
    describe "ApiError.fromResponse"
        [ test "a refusal shows the server's message" <|
            \_ ->
                errorResponse 422 "{\"error\":\"une poule est vide\"}"
                    |> ApiError.fromResponse ignoreBody
                    |> Expect.equal (Err (ServerSaid "une poule est vide"))
        , test "a flagged conflict asks for confirmation" <|
            \_ ->
                errorResponse 409 "{\"error\":\"sûr ?\",\"confirm\":true}"
                    |> ApiError.fromResponse ignoreBody
                    |> Expect.equal (Err (NeedsConfirmation "sûr ?"))
        , test "an unflagged conflict is only shown" <|
            \_ ->
                errorResponse 409 "{\"error\":\"modification simultanée : réessayer\"}"
                    |> ApiError.fromResponse ignoreBody
                    |> Expect.equal (Err (ServerSaid "modification simultanée : réessayer"))
        , test "an error without a message falls back to the status" <|
            \_ ->
                errorResponse 502 "Bad Gateway"
                    |> ApiError.fromResponse ignoreBody
                    |> Expect.equal (Err (Transport (Http.BadStatus 502)))
        , test "a success hands the body to the parser" <|
            \_ ->
                Http.GoodStatus_ { url = "/x", statusCode = 200, statusText = "", headers = Dict.empty } "42"
                    |> ApiError.fromResponse (String.toInt >> Result.fromMaybe "pas un nombre")
                    |> Expect.equal (Ok 42)
        , test "an unparsable success body is a bad body" <|
            \_ ->
                Http.GoodStatus_ { url = "/x", statusCode = 200, statusText = "", headers = Dict.empty } "x"
                    |> ApiError.fromResponse (\_ -> Err "pas un nombre")
                    |> Expect.equal (Err (Transport (Http.BadBody "pas un nombre")))
        ]
