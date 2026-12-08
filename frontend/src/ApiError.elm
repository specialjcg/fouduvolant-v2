module ApiError exposing (ApiError(..), expectJson, expectNothing, fromResponse, toMessage)

{-| Errors of a call to the backend, with the server's own message when it sent one.
-}

import Http
import Json.Decode as D


type ApiError
    = NeedsConfirmation String
    | ServerSaid String
    | Transport Http.Error


expectJson : (Result ApiError a -> msg) -> D.Decoder a -> Http.Expect msg
expectJson toMsg decoder =
    Http.expectStringResponse toMsg
        (fromResponse (D.decodeString decoder >> Result.mapError D.errorToString))


expectNothing : (Result ApiError () -> msg) -> Http.Expect msg
expectNothing toMsg =
    Http.expectStringResponse toMsg (fromResponse (\_ -> Ok ()))


fromResponse : (String -> Result String a) -> Http.Response String -> Result ApiError a
fromResponse parseBody response =
    case response of
        Http.GoodStatus_ _ body ->
            parseBody body |> Result.mapError (Transport << Http.BadBody)

        Http.BadStatus_ meta body ->
            Err (fromErrorBody meta.statusCode body)

        Http.BadUrl_ url ->
            Err (Transport (Http.BadUrl url))

        Http.Timeout_ ->
            Err (Transport Http.Timeout)

        Http.NetworkError_ ->
            Err (Transport Http.NetworkError)


type alias ErrorBody =
    { message : String
    , confirm : Bool
    }


errorBodyDecoder : D.Decoder ErrorBody
errorBodyDecoder =
    D.map2 ErrorBody
        (D.field "error" D.string)
        (D.oneOf [ D.field "confirm" D.bool, D.succeed False ])


fromErrorBody : Int -> String -> ApiError
fromErrorBody status body =
    case D.decodeString errorBodyDecoder body of
        Ok errorBody ->
            if errorBody.confirm then
                NeedsConfirmation errorBody.message

            else
                ServerSaid errorBody.message

        Err _ ->
            Transport (Http.BadStatus status)


toMessage : ApiError -> String
toMessage error =
    case error of
        NeedsConfirmation message ->
            message

        ServerSaid message ->
            message

        Transport (Http.BadStatus code) ->
            "Erreur serveur (" ++ String.fromInt code ++ ")"

        Transport (Http.BadBody detail) ->
            "Réponse invalide : " ++ detail

        Transport Http.NetworkError ->
            "Erreur réseau (backend démarré ?)"

        Transport Http.Timeout ->
            "Délai dépassé"

        Transport (Http.BadUrl url) ->
            "URL invalide : " ++ url
