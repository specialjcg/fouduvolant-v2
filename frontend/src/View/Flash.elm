module View.Flash exposing (errorBanner, flashView, scoreSavedText)

import Html exposing (..)
import Html.Attributes exposing (attribute, class, title)
import Html.Events exposing (onClick)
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


{-| Pinned to the screen rather than inserted at the top of the page, so an
error never shifts what the organiser is looking at.
-}
errorBanner : Maybe String -> Html Msg
errorBanner maybeError =
    case maybeError of
        Just message ->
            div [ class "error-banner", attribute "role" "alert" ]
                [ span [] [ text message ]
                , button [ class "secondary", onClick DismissError, title "Fermer" ] [ text "✕" ]
                ]

        Nothing ->
            text ""
