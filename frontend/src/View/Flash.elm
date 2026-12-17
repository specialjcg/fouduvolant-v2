module View.Flash exposing (flashView, scoreSavedText)

import Html exposing (..)
import Html.Attributes exposing (attribute, class)
import Types exposing (..)


scoreSavedText : ScoreSubmission -> String
scoreSavedText submission =
    let
        score =
            String.fromInt submission.a ++ " – " ++ String.fromInt submission.b
    in
    case submission.action of
        LiveScore ->
            "Set " ++ score ++ " enregistré"

        ScoreCorrection ->
            "Score corrigé : " ++ score


flashView : Maybe Flash -> Html msg
flashView maybeFlash =
    case maybeFlash of
        Just flash ->
            div [ class "flash", attribute "role" "status" ] [ text flash.text ]

        Nothing ->
            text ""
